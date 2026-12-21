//! Cobertura (MEC, bloco mec18): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{CastingPermission, PlayPermissionStart, TargetRef};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Pass priority (and decline attacks) until the stack is empty again.
fn settle(runner: &mut GameRunner) {
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
    panic!("the stack never emptied");
}

/// Try to cast `spell` (free, no targets) for whoever holds priority. `true`
/// when the cast was accepted; the spell then resolves.
fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    let cast = runner.act(GameAction::CastSpell {
        object_id: spell,
        card_id,
        targets: Vec::new(),
        payment_mode: Default::default(),
    });
    if cast.is_err() {
        return false;
    }
    settle(runner);
    true
}

/// End the current turn, declining every attack.
fn pass_to_next_turn(runner: &mut GameRunner) {
    let turn = runner.state().turn_number;
    for _ in 0..120 {
        if runner.state().turn_number > turn {
            return;
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: Vec::new(),
                bands: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(runner.state())
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("ending the turn");
    }
    panic!("the turn never ended");
}

/// Hand priority to `player` within the current step (the other player passes
/// first when needed).
fn give_priority_to(runner: &mut GameRunner, player: PlayerId) {
    for _ in 0..4 {
        match runner.state().waiting_for {
            WaitingFor::Priority { player: holder } if holder == player => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            ref other => panic!("expected a priority window, got {other:?}"),
        }
    }
    panic!("{player:?} never received priority");
}

const GALVANIC_RELAY: &str = "Exile the top card of your library. During your next turn, you may play that card.\nStorm (When you cast this spell, copy it for each spell cast before it this turn.)";

/// Galvanic Relay exiles P0's top card, an instant that draws a card.
fn galvanic_relay_setup() -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    let insight = sc
        .add_spell_to_library_top(P0, "Quick Insight", true)
        .with_mana_cost(free())
        .from_oracle_text("Draw a card.")
        .id();
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let relay = sc
        .add_spell_to_hand_from_oracle(P0, "Galvanic Relay", false, GALVANIC_RELAY)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    assert!(try_cast(&mut runner, relay), "Galvanic Relay is cast");
    (runner, insight)
}

/// CR 611.2a: "During your next turn, you may play that card." The exiled
/// card is unplayable for the rest of this turn and through the opponent's
/// turn, and becomes playable once P0's next turn begins.
#[test]
fn galvanic_relay_plays() {
    let (mut runner, insight) = galvanic_relay_setup();
    let state = runner.state();
    assert_eq!(state.objects[&insight].zone, Zone::Exile);
    assert!(
        state.objects[&insight]
            .casting_permissions
            .iter()
            .any(|p| matches!(
                p,
                CastingPermission::PlayFromExile {
                    starts: PlayPermissionStart::GranteeNextTurn,
                    granted_to,
                    ..
                } if *granted_to == P0
            )),
        "the exiled card carries a dormant play permission for P0"
    );
    assert!(
        !try_cast(&mut runner, insight),
        "the window has not opened during the turn Galvanic Relay resolved"
    );

    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P1);
    give_priority_to(&mut runner, P0);
    assert!(
        !try_cast(&mut runner, insight),
        "the opponent's turn is not P0's next turn"
    );

    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P0);
    give_priority_to(&mut runner, P0);
    let hand_before = runner.state().players[0].hand.len();
    assert!(
        try_cast(&mut runner, insight),
        "the card is playable during P0's next turn"
    );
    assert_eq!(runner.state().objects[&insight].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].hand.len(), hand_before + 1);
}

/// CR 514.2 control: the window is that one turn. Left unplayed, the card
/// cannot be played once P0's next turn has ended.
#[test]
fn galvanic_relay_window_closes_after_that_turn() {
    let (mut runner, insight) = galvanic_relay_setup();
    pass_to_next_turn(&mut runner);
    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P0);
    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P1);
    give_priority_to(&mut runner, P0);
    assert!(
        !try_cast(&mut runner, insight),
        "the permission ended with P0's next turn"
    );
    assert!(
        runner.state().objects[&insight]
            .casting_permissions
            .is_empty(),
        "the expired grant is pruned"
    );
}

const CASEY_AND_RAPH: &str = "When Casey & Raph enter, choose one or both. Each mode must target a different player.\n\u{2022} Target player exiles the top card of their library. Until that player's next end step, they may play that card without paying its mana cost.\n\u{2022} Target player creates two Treasure tokens.";

/// Resolve Casey & Raph's enter trigger with `modes`, choosing `targets` for
/// them in order.
fn drive_casey_trigger(runner: &mut GameRunner, modes: &[usize], targets: &[PlayerId]) {
    let mut next_target = targets.iter();
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::AbilityModeChoice { .. } => {
                runner
                    .act(GameAction::SelectModes {
                        indices: modes.to_vec(),
                    })
                    .expect("choose Casey & Raph's modes");
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                let player = *next_target.next().expect("a target for each chosen mode");
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(player)),
                    })
                    .expect("choose a mode's target player");
            }
            other => panic!("unexpected state while resolving Casey & Raph: {other:?}"),
        }
    }
    panic!("Casey & Raph's trigger never resolved");
}

/// P0 casts Casey & Raph; P1's top card is an instant costing {5}{U} that
/// draws a card. Returns the runner (trigger on the stack) and that card.
fn casey_setup() -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let insight = sc
        .add_spell_to_library_top(P1, "Costly Insight", true)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 5,
        })
        .from_oracle_text("Draw a card.")
        .id();
    let casey = sc
        .add_creature_to_hand_from_oracle(P0, "Casey & Raph, Hotheads", 4, 4, CASEY_AND_RAPH)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&casey].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: casey,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast Casey & Raph");
    (runner, casey, insight)
}

fn treasures(runner: &GameRunner, player: PlayerId) -> usize {
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.controller == player && o.name == "Treasure")
        .count()
}

/// CR 611.2a + CR 118.9 + CR 115.1: both modes, each at a different player.
/// P1 exiles their top card and may play it for free until P1's next end
/// step — on P0's turn (it is an instant) and on P1's own turn — while P0
/// creates the two Treasures and cannot play P1's card.
#[test]
fn casey_and_raph_plays() {
    let (mut runner, _casey, insight) = casey_setup();
    drive_casey_trigger(&mut runner, &[0, 1], &[P1, P0]);
    let state = runner.state();
    assert_eq!(state.objects[&insight].zone, Zone::Exile);
    assert_eq!(treasures(&runner, P0), 2, "P0 created two Treasures");
    assert_eq!(treasures(&runner, P1), 0);

    assert!(
        !try_cast(&mut runner, insight),
        "P0 is not the player who may play the card"
    );
    give_priority_to(&mut runner, P1);
    let hand_before = runner.state().players[1].hand.len();
    assert!(
        try_cast(&mut runner, insight),
        "P1 plays the exiled instant without paying {{5}}{{U}}"
    );
    assert_eq!(runner.state().objects[&insight].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[1].hand.len(), hand_before + 1);
}

/// CR 513.1 control: the window is "until that player's next end step" —
/// P1's, not P0's. It survives P0's end step and is still open during P1's
/// turn, then ends at P1's end step.
#[test]
fn casey_and_raph_window_ends_at_that_players_end_step() {
    let (mut runner, _casey, insight) = casey_setup();
    drive_casey_trigger(&mut runner, &[0], &[P1]);
    assert_eq!(treasures(&runner, P0) + treasures(&runner, P1), 0);

    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P1);
    assert!(
        !runner.state().objects[&insight]
            .casting_permissions
            .is_empty(),
        "P0's end step is not P1's end step"
    );

    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P0);
    assert!(
        runner.state().objects[&insight]
            .casting_permissions
            .is_empty(),
        "the permission ended at P1's end step"
    );
    give_priority_to(&mut runner, P1);
    assert!(!try_cast(&mut runner, insight), "the window has closed");
}

const ARCADE_GANNON: &str = "{T}: Draw a card, then discard a card. Put a quest counter on Arcade Gannon.\nFor Auld Lang Syne \u{2014} Once during each of your turns, you may cast an artifact or Human spell from your graveyard with mana value less than or equal to the number of quest counters on Arcade Gannon.";

struct GannonBoard {
    runner: GameRunner,
    gannon: ObjectId,
    relic: ObjectId,
    friend: ObjectId,
    heavy_relic: ObjectId,
    plan: ObjectId,
}

/// P0 controls Arcade Gannon with `quest` quest counters and six colorless
/// mana. Graveyard: an artifact of mana value 2, a Human creature of mana
/// value 2, an artifact of mana value 3 and a sorcery of mana value 1.
fn gannon_board(quest: u32) -> GannonBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let gannon = sc
        .add_creature(P0, "Arcade Gannon", 2, 3)
        .from_oracle_text(ARCADE_GANNON)
        .id();
    sc.with_counter(gannon, CounterType::Generic("quest".to_string()), quest);
    let relic = sc
        .add_artifact_to_graveyard(P0, "Old Relic")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let friend = sc
        .add_creature_to_graveyard(P0, "Old Friend", 2, 2)
        .with_subtypes(vec!["Human"])
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let heavy_relic = sc
        .add_artifact_to_graveyard(P0, "Heavy Relic")
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let plan = sc
        .add_spell_to_graveyard(P0, "Old Plan", false)
        .with_mana_cost(ManaCost::generic(1))
        .from_oracle_text("Draw a card.")
        .id();
    sc.with_mana_pool(
        P0,
        (0..6)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    GannonBoard {
        runner: sc.build(),
        gannon,
        relic,
        friend,
        heavy_relic,
        plan,
    }
}

fn quest_counters(runner: &GameRunner, gannon: ObjectId) -> u32 {
    runner.state().objects[&gannon]
        .counters
        .get(&CounterType::Generic("quest".to_string()))
        .copied()
        .unwrap_or(0)
}

/// CR 601.2a + CR 202.3: with two quest counters, an artifact of mana value
/// 2 is cast from the graveyard and resolves onto the battlefield. The
/// permission is once during each of your turns, so the Human of mana value 2
/// cannot follow it.
#[test]
fn arcade_gannon_plays() {
    let GannonBoard {
        mut runner,
        relic,
        friend,
        ..
    } = gannon_board(2);
    assert!(
        try_cast(&mut runner, relic),
        "an artifact with mana value 2 is castable from the graveyard"
    );
    assert_eq!(runner.state().objects[&relic].zone, Zone::Battlefield);
    assert!(
        !try_cast(&mut runner, friend),
        "only once during each of your turns"
    );
    assert_eq!(runner.state().objects[&friend].zone, Zone::Graveyard);
}

/// Control: the mana value cap follows the quest counters and the type is
/// artifact or Human. With two counters, the mana value 3 artifact and the
/// sorcery are refused while the Human is accepted; the {T} ability adds a
/// quest counter.
#[test]
fn arcade_gannon_cap_follows_quest_counters() {
    let GannonBoard {
        mut runner,
        gannon,
        friend,
        heavy_relic,
        plan,
        ..
    } = gannon_board(2);
    assert!(
        !try_cast(&mut runner, heavy_relic),
        "mana value 3 is above two quest counters"
    );
    assert!(
        !try_cast(&mut runner, plan),
        "a sorcery is neither an artifact nor a Human"
    );
    assert!(
        try_cast(&mut runner, friend),
        "a Human spell with mana value 2 is castable"
    );
    assert_eq!(runner.state().objects[&friend].zone, Zone::Battlefield);

    runner
        .act(GameAction::ActivateAbility {
            source_id: gannon,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activate Arcade Gannon");
    settle(&mut runner);
    assert_eq!(
        quest_counters(&runner, gannon),
        3,
        "{{T}} adds a quest counter"
    );
}

const RAUL: &str = "Once during each of your turns, you may cast a spell from among cards in your graveyard that were milled this turn.\n{T}: Each player mills a card. (They each put the top card of their library into their graveyard.)";

struct RaulBoard {
    runner: GameRunner,
    raul: ObjectId,
    fresh: ObjectId,
    old: ObjectId,
    theirs: ObjectId,
}

/// P0 controls Raul with three colorless mana. P0's top card is an instant
/// that draws a card, P1's top card is another, and P0's graveyard already
/// holds an instant put there before this turn.
fn raul_board() -> RaulBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    let fresh = sc
        .add_spell_to_library_top(P0, "Fresh Insight", true)
        .with_mana_cost(ManaCost::generic(1))
        .from_oracle_text("Draw a card.")
        .id();
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let theirs = sc
        .add_spell_to_library_top(P1, "Their Insight", true)
        .with_mana_cost(ManaCost::generic(1))
        .from_oracle_text("Draw a card.")
        .id();
    let old = sc
        .add_spell_to_graveyard(P0, "Old Insight", true)
        .with_mana_cost(ManaCost::generic(1))
        .from_oracle_text("Draw a card.")
        .id();
    let raul = sc
        .add_creature(P0, "Raul, Trouble Shooter", 1, 4)
        .from_oracle_text(RAUL)
        .id();
    sc.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    RaulBoard {
        runner: sc.build(),
        raul,
        fresh,
        old,
        theirs,
    }
}

fn raul_mills(runner: &mut GameRunner, raul: ObjectId) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: raul,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activate Raul");
    settle(runner);
}

/// CR 701.17a + CR 601.2a: Raul's {T} mills a card from each library; the
/// card P0 milled this turn is cast from P0's graveyard. The card that was
/// already in the graveyard and the card P1 milled are not offered.
#[test]
fn raul_plays() {
    let RaulBoard {
        mut runner,
        raul,
        fresh,
        old,
        theirs,
    } = raul_board();
    assert!(
        !try_cast(&mut runner, fresh),
        "the card is still in the library"
    );
    raul_mills(&mut runner, raul);
    assert_eq!(runner.state().objects[&fresh].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&theirs].zone, Zone::Graveyard);
    assert!(
        !try_cast(&mut runner, old),
        "a card put into the graveyard before this turn was not milled this turn"
    );
    assert!(
        !try_cast(&mut runner, theirs),
        "P1's milled card is not in P0's graveyard"
    );
    let hand_before = runner.state().players[0].hand.len();
    assert!(
        try_cast(&mut runner, fresh),
        "the card milled this turn is cast from the graveyard"
    );
    assert_eq!(runner.state().players[0].hand.len(), hand_before + 1);
}

/// CR 400.7 control: the mark lasts only the turn the card was milled. A
/// card milled on P0's turn and left in the graveyard is not castable on
/// P0's next turn.
#[test]
fn raul_milled_mark_lasts_one_turn() {
    let RaulBoard {
        mut runner,
        raul,
        fresh,
        ..
    } = raul_board();
    raul_mills(&mut runner, raul);
    pass_to_next_turn(&mut runner);
    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P0);
    give_priority_to(&mut runner, P0);
    assert!(!try_cast(&mut runner, fresh), "milled on an earlier turn");
    assert_eq!(runner.state().objects[&fresh].zone, Zone::Graveyard);
}
