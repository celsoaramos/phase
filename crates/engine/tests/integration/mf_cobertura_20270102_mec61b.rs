//! Cobertura (faixa C, mec61b): Yavimaya Bloomsage // Channel played end to
//! end — the end-step trigger prepares the Bloomsage, its controller casts the
//! copy of Channel on a later turn, and the copy's grant pays 1 life for {C}.

use engine::ai_support::legal_actions;
use engine::game::game_object::BackFaceData;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::parser::oracle::parse_oracle_text;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card::LayoutKind;
use engine::types::card_type::{CardType, CoreType};
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, PlayerManaAbilityRef};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const BLOOMSAGE: &str = "At the beginning of your end step, put a +1/+1 counter on target creature you control. Then if that creature has power 7 or greater, this creature becomes prepared. (While it's prepared, you may cast a copy of its spell. Doing so unprepares it.)";

const CHANNEL: &str = "Until end of turn, any time you could activate a mana ability, you may pay 1 life. If you do, add {C}.";

/// The printed prepare spell (face b): Channel, {G}{G} sorcery.
fn channel_face() -> BackFaceData {
    let card_types = CardType {
        core_types: vec![CoreType::Sorcery],
        ..CardType::default()
    };
    let parsed = parse_oracle_text(CHANNEL, "Channel", &[], &["Sorcery".to_string()], &[]);
    BackFaceData {
        name: "Channel".to_string(),
        card_types,
        mana_cost: ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 0,
        },
        abilities: parsed.abilities,
        color: vec![ManaColor::Green],
        layout_kind: Some(LayoutKind::Prepare),
        ..BackFaceData::default()
    }
}

/// Plays on, without attacking or blocking, until `done`; the end-step
/// trigger's target prompt is answered with `target`.
fn play_until(runner: &mut GameRunner, target: ObjectId, done: impl Fn(&GameRunner) -> bool) {
    for _ in 0..400 {
        if done(runner) {
            return;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(target)),
                }
            }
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
    panic!("never got there");
}

fn quiet_at(runner: &GameRunner, player: PlayerId, phase: Phase) -> bool {
    matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && runner.state().stack.is_empty()
        && runner.state().active_player == player
        && runner.state().phase == phase
}

fn offers_prepared_copy(runner: &GameRunner, source: ObjectId) -> bool {
    legal_actions(runner.state())
        .iter()
        .any(|action| matches!(action, GameAction::CastPreparedCopy { source: s } if *s == source))
}

fn player_mana_offers(runner: &GameRunner) -> Vec<PlayerManaAbilityRef> {
    legal_actions(runner.state())
        .into_iter()
        .filter_map(|action| match action {
            GameAction::ActivatePlayerManaAbility { ability } => Some(ability),
            _ => None,
        })
        .collect()
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

/// Three players, P0 in its postcombat main phase with Yavimaya Bloomsage
/// (face b: Channel), a creature of power `power`, and two Forests; every
/// library holds cards for the turns played. Returns the runner, the
/// Bloomsage and the creature the trigger targets.
fn bloomsage_board(power: i32) -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 61);
    s.at_phase(Phase::PostCombatMain);
    for player in [P0, P1, P2] {
        for index in 0..8 {
            s.add_card_to_library_top(player, &format!("Quiet Card {index}"));
        }
    }
    s.add_basic_land(P0, ManaColor::Green);
    s.add_basic_land(P0, ManaColor::Green);
    let bloomsage = s
        .add_creature_from_oracle(P0, "Yavimaya Bloomsage", 2, 2, BLOOMSAGE)
        .id();
    let big = s.add_creature(P0, "Big Beast", power, power).id();
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&bloomsage)
        .unwrap()
        .back_face = Some(channel_face());
    (runner, bloomsage, big)
}

/// CR 603.3 + CR 722.3a: the end-step trigger puts the counter on the 6-power
/// creature, which reaches 7 and prepares the Bloomsage. CR 722.3c + CR 307.1:
/// on P0's next turn, in a main phase, P0 casts the copy of Channel, and the
/// Bloomsage loses the prepared designation as the spell becomes cast; the
/// copy resolves and P0 pays 1 life for each {C} (CR 118.3), while the
/// opponents cannot.
#[test]
fn bloomsage_prepares_and_its_channel_copy_pays_life_for_colorless() {
    let (mut runner, bloomsage, big) = bloomsage_board(6);
    play_until(&mut runner, big, |r| quiet_at(r, P0, Phase::End));
    assert_eq!(runner.state().objects[&big].power, Some(7));
    assert!(
        runner.state().objects[&bloomsage].prepared.is_some(),
        "power 7 prepares the Bloomsage"
    );
    assert!(
        !offers_prepared_copy(&runner, bloomsage),
        "a sorcery copy waits for a main phase (CR 307.1)"
    );

    play_until(&mut runner, big, |r| quiet_at(r, P0, Phase::PreCombatMain));
    assert!(runner.state().objects[&bloomsage].prepared.is_some());
    assert!(offers_prepared_copy(&runner, bloomsage));
    runner
        .act(GameAction::CastPreparedCopy { source: bloomsage })
        .expect("cast the copy of Channel");
    // Pay {G}{G} if the engine asks for it.
    for _ in 0..4 {
        if let WaitingFor::ManaPayment { .. } = runner.state().waiting_for {
            runner.act(GameAction::PassPriority).expect("auto-pay");
        } else {
            break;
        }
    }
    let top = runner
        .state()
        .stack
        .last()
        .expect("the copy is on the stack");
    let copy = top.id;
    assert_eq!(runner.state().objects[&copy].name, "Channel");
    assert!(
        runner.state().objects[&bloomsage].prepared.is_none(),
        "casting the copy unprepares the Bloomsage"
    );
    runner.resolve_top();
    assert!(runner.state().stack.is_empty());

    let offers = player_mana_offers(&runner);
    assert_eq!(
        offers.len(),
        1,
        "P0 has the granted mana ability: {offers:?}"
    );
    let life_before = life(&runner, P0);
    for paid in 1..=2 {
        runner
            .act(GameAction::ActivatePlayerManaAbility { ability: offers[0] })
            .expect("pay 1 life for {C}");
        assert_eq!(life(&runner, P0), life_before - paid);
        assert_eq!(
            runner.state().players[0]
                .mana_pool
                .count_color(ManaType::Colorless),
            paid as usize
        );
    }
    assert_eq!(life(&runner, P1), 20);
    assert_eq!(life(&runner, P2), 20);
}

/// Control: power 5 + 1 = 6 falls short of 7, so the Bloomsage stays
/// unprepared and no copy of Channel is offered on the next turn.
#[test]
fn bloomsage_stays_unprepared_below_power_seven() {
    let (mut runner, bloomsage, big) = bloomsage_board(5);
    play_until(&mut runner, big, |r| quiet_at(r, P0, Phase::End));
    assert_eq!(runner.state().objects[&big].power, Some(6));
    assert!(runner.state().objects[&bloomsage].prepared.is_none());
    play_until(&mut runner, big, |r| quiet_at(r, P0, Phase::PreCombatMain));
    assert!(!offers_prepared_copy(&runner, bloomsage));
    assert!(player_mana_offers(&runner).is_empty());
}
