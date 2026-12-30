//! Cobertura (MEC, bloco mec20): cartas da fila jogadas pelo motor.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

/// Answer every prompt (X = `x`, choosing `targets` when asked) and pass
/// priority until the stack is empty again.
fn settle(runner: &mut GameRunner, targets: &[TargetRef], x: u32) {
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: targets.to_vec(),
            },
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
    panic!("the stack never emptied");
}

/// Cast `spell` for X = `x`, choosing `targets`, and let it resolve.
fn cast_at(runner: &mut GameRunner, spell: ObjectId, targets: &[TargetRef], x: u32) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    settle(runner, targets, x);
}

/// Attack P1 with `attackers` and play the turn out to the second main phase.
fn attack_with(runner: &mut GameRunner, attackers: &[ObjectId]) {
    for _ in 0..60 {
        let state = runner.state();
        if state.phase == Phase::PostCombatMain {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: attackers
                    .iter()
                    .map(|&id| (id, AttackTarget::Player(P1)))
                    .collect(),
                bands: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("combat action");
    }
    panic!("combat never ended");
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

fn objects(ids: &[ObjectId]) -> Vec<TargetRef> {
    ids.iter().map(|&id| TargetRef::Object(id)).collect()
}

const PINGER: &str = "{T}: This creature deals 1 damage to any target.";

struct PreventBoard {
    runner: GameRunner,
    spell: ObjectId,
    /// P0's 2/2, 3/3 and 4/4 attackers.
    attackers: [ObjectId; 3],
    /// P0's 1/1 creature with "{T}: deal 1 damage to any target".
    pinger: ObjectId,
}

/// P0 holds `oracle` as an instant costing `cost` and controls three vanilla
/// attackers plus a pinger; P1 has no creatures and 20 life.
fn prevent_board(name: &str, oracle: &str, cost: ManaCost) -> PreventBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let attackers = [
        sc.add_creature(P0, "Two Striker", 2, 2).id(),
        sc.add_creature(P0, "Three Striker", 3, 3).id(),
        sc.add_creature(P0, "Four Striker", 4, 4).id(),
    ];
    let pinger = sc
        .add_creature(P0, "Ping Adept", 1, 1)
        .from_oracle_text(PINGER)
        .id();
    let spell = sc
        .add_spell_to_hand(P0, name, true)
        .from_oracle_text(oracle)
        .with_mana_cost(cost)
        .id();
    PreventBoard {
        runner: sc.build(),
        spell,
        attackers,
        pinger,
    }
}

/// Tap the pinger to deal 1 damage to P1.
fn ping_p1(runner: &mut GameRunner, pinger: ObjectId) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: pinger,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("the pinger activates");
    settle(runner, &[TargetRef::Player(P1)], 0);
}

// ---------------------------------------------------------------------------
// Soul Parry — "Prevent all damage one or two target creatures would deal this turn."
// ---------------------------------------------------------------------------

const SOUL_PARRY: &str = "Prevent all damage one or two target creatures would deal this turn.";

#[test]
fn soul_parry_plays() {
    let PreventBoard {
        mut runner,
        spell,
        attackers: [two, three, four],
        pinger,
    } = prevent_board("Soul Parry", SOUL_PARRY, free());
    // CR 601.2c: two sources announced for the one instance of "target".
    cast_at(&mut runner, spell, &objects(&[three, pinger]), 0);
    // CR 615.1a: the pinger's noncombat damage is prevented too ("all damage").
    ping_p1(&mut runner, pinger);
    assert_eq!(life(&runner, P1), 20, "the chosen pinger deals no damage");
    attack_with(&mut runner, &[two, three, four]);
    assert_eq!(
        life(&runner, P1),
        14,
        "only the unchosen 2/2 and 4/4 deal combat damage"
    );
}

#[test]
fn soul_parry_with_one_target_shields_only_that_creature() {
    let PreventBoard {
        mut runner,
        spell,
        attackers: [two, three, four],
        pinger,
    } = prevent_board("Soul Parry", SOUL_PARRY, free());
    cast_at(&mut runner, spell, &objects(&[four]), 0);
    ping_p1(&mut runner, pinger);
    assert_eq!(
        life(&runner, P1),
        19,
        "an unchosen pinger still deals damage"
    );
    attack_with(&mut runner, &[two, three, four]);
    assert_eq!(
        life(&runner, P1),
        14,
        "the 2/2 and 3/3 connect, the 4/4 does not"
    );
}

#[test]
fn soul_parry_cannot_name_three_creatures() {
    let PreventBoard {
        mut runner,
        spell,
        attackers: [two, three, four],
        ..
    } = prevent_board("Soul Parry", SOUL_PARRY, free());
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    // CR 601.2c: "one or two" bounds the announcement at two sources.
    assert!(runner
        .act(GameAction::SelectTargets {
            targets: objects(&[two, three, four]),
        })
        .is_err());
}

// ---------------------------------------------------------------------------
// Serene Sunset — "Prevent all combat damage X target creatures would deal this turn."
// ---------------------------------------------------------------------------

const SERENE_SUNSET: &str = "Prevent all combat damage X target creatures would deal this turn.";

fn x_cost() -> ManaCost {
    ManaCost::Cost {
        shards: vec![ManaCostShard::X],
        generic: 0,
    }
}

#[test]
fn serene_sunset_plays() {
    let PreventBoard {
        mut runner,
        spell,
        attackers: [two, three, four],
        pinger,
    } = prevent_board("Serene Sunset", SERENE_SUNSET, x_cost());
    give_mana(&mut runner, &[ManaType::Colorless; 3]);
    // CR 107.3a + CR 601.2c: X = 3 announces exactly three target creatures.
    cast_at(&mut runner, spell, &objects(&[three, four, pinger]), 3);
    // CR 615.1a: only combat damage is prevented, so the pinger still hits.
    ping_p1(&mut runner, pinger);
    assert_eq!(life(&runner, P1), 19, "noncombat damage is not prevented");
    attack_with(&mut runner, &[two, three, four]);
    assert_eq!(life(&runner, P1), 17, "only the unchosen 2/2 connects");
}

#[test]
fn serene_sunset_for_x_one_shields_one_attacker() {
    let PreventBoard {
        mut runner,
        spell,
        attackers: [two, three, four],
        ..
    } = prevent_board("Serene Sunset", SERENE_SUNSET, x_cost());
    give_mana(&mut runner, &[ManaType::Colorless; 1]);
    cast_at(&mut runner, spell, &objects(&[two]), 1);
    attack_with(&mut runner, &[two, three, four]);
    assert_eq!(life(&runner, P1), 13, "the 3/3 and 4/4 connect");
}

#[test]
fn unprevented_attack_deals_full_damage() {
    let PreventBoard {
        mut runner,
        attackers: [two, three, four],
        ..
    } = prevent_board("Serene Sunset", SERENE_SUNSET, x_cost());
    attack_with(&mut runner, &[two, three, four]);
    assert_eq!(life(&runner, P1), 11);
}

// ---------------------------------------------------------------------------
// Terrifying Presence — "Prevent all combat damage that would be dealt by
// creatures other than target creature this turn."
// ---------------------------------------------------------------------------

const TERRIFYING_PRESENCE: &str =
    "Prevent all combat damage that would be dealt by creatures other than target creature this turn.";

#[test]
fn terrifying_presence_plays() {
    let PreventBoard {
        mut runner,
        spell,
        attackers: [two, three, four],
        pinger,
    } = prevent_board("Terrifying Presence", TERRIFYING_PRESENCE, free());
    // CR 115.1a: the target is the one creature left out of the prevention.
    cast_at(&mut runner, spell, &objects(&[four]), 0);
    // CR 615.1a: noncombat damage from the other creatures still happens.
    ping_p1(&mut runner, pinger);
    assert_eq!(life(&runner, P1), 19, "noncombat damage is not prevented");
    attack_with(&mut runner, &[two, three, four]);
    assert_eq!(life(&runner, P1), 15, "only the chosen 4/4 connects");
}

#[test]
fn terrifying_presence_spares_whichever_creature_is_chosen() {
    let PreventBoard {
        mut runner,
        spell,
        attackers: [two, three, four],
        ..
    } = prevent_board("Terrifying Presence", TERRIFYING_PRESENCE, free());
    cast_at(&mut runner, spell, &objects(&[two]), 0);
    attack_with(&mut runner, &[two, three, four]);
    assert_eq!(life(&runner, P1), 18, "only the chosen 2/2 connects");
}

// ---------------------------------------------------------------------------
// Kiora, the Crashing Wave / Dovin, Hand of Control — "Until your next turn,
// prevent all damage that would be dealt to and dealt by target permanent an
// opponent controls."
// ---------------------------------------------------------------------------

const KIORA: &str = "+1: Until your next turn, prevent all damage that would be dealt to and dealt by target permanent an opponent controls.\n−1: Draw a card. You may play an additional land this turn.\n−5: You get an emblem with \"At the beginning of your end step, create a 9/9 blue Kraken creature token.\"";

const DOVIN: &str = "Artifact, instant, and sorcery spells your opponents cast cost {1} more to cast.\n−1: Until your next turn, prevent all damage that would be dealt to and dealt by target permanent an opponent controls.";

struct WalkerBoard {
    runner: GameRunner,
    walker: ObjectId,
    /// P1's 3/3 the walker shields.
    brute: ObjectId,
    /// P1's second 3/3, never chosen.
    other: ObjectId,
    bolts: [ObjectId; 3],
}

/// P0 controls a planeswalker with `oracle`; P1 controls two 3/3s; P0 holds
/// three free 3-damage bolts.
fn walker_board(name: &str, subtype: &str, loyalty: u32, oracle: &str) -> WalkerBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C", "Filler D"]);
    sc.with_library_top(P1, &["Filler E", "Filler F", "Filler G", "Filler H"]);
    let walker = sc
        .add_planeswalker_from_oracle(P0, name, subtype, loyalty, oracle)
        .id();
    let brute = sc.add_creature(P1, "Raging Brute", 3, 3).id();
    let other = sc.add_creature(P1, "Second Brute", 3, 3).id();
    let bolts = [
        bolt(&mut sc, "Bolt One"),
        bolt(&mut sc, "Bolt Two"),
        bolt(&mut sc, "Bolt Three"),
    ];
    WalkerBoard {
        runner: sc.build(),
        walker,
        brute,
        other,
        bolts,
    }
}

fn bolt(sc: &mut GameScenario, name: &str) -> ObjectId {
    sc.add_spell_to_hand(P0, name, true)
        .from_oracle_text("~ deals 3 damage to any target.")
        .with_mana_cost(free())
        .id()
}

fn on_battlefield(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].zone == engine::types::zones::Zone::Battlefield
}

/// Play turns until `player`'s next turn begins; P1 attacks P0 with
/// `p1_attackers` on its turn.
fn play_until_turn_of(runner: &mut GameRunner, player: PlayerId, p1_attackers: &[ObjectId]) {
    let start = runner.state().turn_number;
    for _ in 0..400 {
        let state = runner.state();
        if state.turn_number > start
            && state.active_player == player
            && state.phase == Phase::PreCombatMain
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::DeclareAttackers { player: P1, .. } => GameAction::DeclareAttackers {
                attacks: p1_attackers
                    .iter()
                    .map(|&id| (id, AttackTarget::Player(P0)))
                    .collect(),
                bands: Vec::new(),
            },
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: Vec::new(),
                bands: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("turn action");
    }
    panic!("{player:?}'s turn never came");
}

fn activate_walker(runner: &mut GameRunner, walker: ObjectId, index: usize, target: ObjectId) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: walker,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("the loyalty ability activates");
    settle(runner, &objects(&[target]), 0);
}

/// CR 615.1a + CR 611.2a: the chosen permanent neither takes nor deals damage
/// until the walker's controller's next turn; the other 3/3 is unaffected.
fn walker_shields_until_next_turn(name: &str, subtype: &str, loyalty: u32, oracle: &str) {
    let WalkerBoard {
        mut runner,
        walker,
        brute,
        other,
        bolts: [first, second, third],
    } = walker_board(name, subtype, loyalty, oracle);
    activate_walker(&mut runner, walker, 0, brute);
    cast_at(&mut runner, first, &objects(&[brute]), 0);
    assert!(
        on_battlefield(&runner, brute),
        "damage to the chosen 3/3 is prevented"
    );
    cast_at(&mut runner, second, &objects(&[other]), 0);
    assert!(
        !on_battlefield(&runner, other),
        "the unchosen 3/3 still takes damage"
    );
    play_until_turn_of(&mut runner, P0, &[brute]);
    assert_eq!(
        life(&runner, P0),
        20,
        "damage dealt by the chosen 3/3 is prevented"
    );
    cast_at(&mut runner, third, &objects(&[brute]), 0);
    assert!(
        !on_battlefield(&runner, brute),
        "the shield ends as P0's next turn begins"
    );
}

#[test]
fn kiora_the_crashing_wave_plays() {
    walker_shields_until_next_turn("Kiora, the Crashing Wave", "Kiora", 2, KIORA);
}

#[test]
fn dovin_hand_of_control_plays() {
    walker_shields_until_next_turn("Dovin, Hand of Control", "Dovin", 5, DOVIN);
}

#[test]
fn unshielded_brute_hits_on_its_turn() {
    let WalkerBoard {
        mut runner, brute, ..
    } = walker_board("Kiora, the Crashing Wave", "Kiora", 2, KIORA);
    play_until_turn_of(&mut runner, P0, &[brute]);
    assert_eq!(life(&runner, P0), 17);
}

// ---------------------------------------------------------------------------
// Encircling Fissure — "Prevent all combat damage that would be dealt this turn
// by creatures target opponent controls." + Awaken 2—{4}{W}
// ---------------------------------------------------------------------------

const ENCIRCLING_FISSURE: &str = "Prevent all combat damage that would be dealt this turn by creatures target opponent controls.\nAwaken 2—{4}{W} (If you cast this spell for {4}{W}, also put two +1/+1 counters on target land you control and it becomes a 0/0 Elemental creature with haste. It's still a land.)";

struct FissureBoard {
    runner: GameRunner,
    fissure: ObjectId,
    /// P0's 2/2 attacker.
    striker: ObjectId,
    /// P1's 3/3 blocker.
    wall: ObjectId,
    /// P0's land, the awaken target.
    land: ObjectId,
}

fn fissure_board() -> FissureBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let striker = sc.add_creature(P0, "Two Striker", 2, 2).id();
    let wall = sc.add_creature(P1, "Brute Wall", 3, 3).id();
    let land = sc.add_land(P0, "Quiet Field").id();
    let fissure = sc
        .add_spell_to_hand(P0, "Encircling Fissure", true)
        .from_oracle_text_with_keywords(&["Awaken"], ENCIRCLING_FISSURE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 2,
        })
        .id();
    FissureBoard {
        runner: sc.build(),
        fissure,
        striker,
        wall,
        land,
    }
}

/// P0 attacks P1 with `attacker`; P1 blocks it with `blocker`. Plays out to
/// the second main phase.
fn attack_into_block(runner: &mut GameRunner, attacker: ObjectId, blocker: ObjectId) {
    for _ in 0..60 {
        let state = runner.state();
        if state.phase == Phase::PostCombatMain {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![(attacker, AttackTarget::Player(P1))],
                bands: Vec::new(),
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![(blocker, attacker)],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("combat action");
    }
    panic!("combat never ended");
}

fn damage_on(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

#[test]
fn encircling_fissure_plays() {
    let FissureBoard {
        mut runner,
        fissure,
        striker,
        wall,
        ..
    } = fissure_board();
    give_mana(
        &mut runner,
        &[ManaType::White, ManaType::Colorless, ManaType::Colorless],
    );
    // CR 109.4: the opponent is the target; its creatures are the sources.
    cast_at(&mut runner, fissure, &[TargetRef::Player(P1)], 0);
    attack_into_block(&mut runner, striker, wall);
    assert!(
        on_battlefield(&runner, striker),
        "the blocker's combat damage is prevented"
    );
    assert_eq!(
        damage_on(&runner, wall),
        2,
        "P0's own attacker still deals damage"
    );
}

#[test]
fn encircling_fissure_with_awaken_animates_the_land_too() {
    use engine::types::actions::AlternativeCastDecision;
    let FissureBoard {
        mut runner,
        fissure,
        striker,
        wall,
        land,
    } = fissure_board();
    give_mana(
        &mut runner,
        &[
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    let card_id = runner.state().objects[&fissure].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: fissure,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::AlternativeCastChoice { .. }
    ));
    runner
        .act(GameAction::ChooseAlternativeCast {
            choice: AlternativeCastDecision::Alternative,
        })
        .expect("cast for the awaken cost");
    // CR 702.113a: the awaken rider adds its own slot for a land P0 controls.
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection {
                target_slots,
                selection,
                ..
            } => {
                let slot = &target_slots[selection.current_slot];
                let pick = if slot.legal_targets.contains(&TargetRef::Player(P1)) {
                    TargetRef::Player(P1)
                } else {
                    TargetRef::Object(land)
                };
                GameAction::SelectTargets {
                    targets: vec![pick],
                }
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("legal action");
    }
    let awakened = &runner.state().objects[&land];
    assert!(
        awakened
            .card_types
            .core_types
            .contains(&engine::types::card_type::CoreType::Creature),
        "the awakened land is a creature"
    );
    assert_eq!(
        awakened
            .counters
            .get(&engine::types::counter::CounterType::Plus1Plus1)
            .copied(),
        Some(2),
        "two +1/+1 counters on the land"
    );
    attack_into_block(&mut runner, striker, wall);
    assert!(
        on_battlefield(&runner, striker),
        "the prevention still applies"
    );
}

#[test]
fn unshielded_block_kills_the_attacker() {
    let FissureBoard {
        mut runner,
        striker,
        wall,
        ..
    } = fissure_board();
    attack_into_block(&mut runner, striker, wall);
    assert!(!on_battlefield(&runner, striker));
}
