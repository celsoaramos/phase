//! MagicFinder coverage, lane C (mec58): cards played through the engine with
//! their real Oracle text, each beside a control case, on a three-player
//! table.

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{PayCostKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

// ---------------------------------------------------------------------------
// Inferno Trap
// ---------------------------------------------------------------------------

const INFERNO_TRAP: &str = "If you've been dealt damage by two or more creatures this turn, you may pay {R} rather than pay this spell's mana cost.\nInferno Trap deals 4 damage to target creature.";

struct TrapBoard {
    runner: GameRunner,
    trap: ObjectId,
    mountains: Vec<ObjectId>,
    target: ObjectId,
}

/// Three players. P1 is the active player and attacks `defender` with
/// `attackers` different 2/2 creatures; combat damage is dealt, and then P0
/// (Inferno Trap in hand, four Mountains) holds priority after combat. P2
/// controls the 4/4 the Trap aims at.
fn inferno_trap_after_combat(attackers: usize, defender: PlayerId) -> TrapBoard {
    let mut s = GameScenario::new_n_player(3, 58);
    s.at_phase(Phase::PreCombatMain);
    let attacker_ids: Vec<ObjectId> = (0..attackers)
        .map(|i| s.add_creature(P1, &format!("Raider {i}"), 2, 2).id())
        .collect();
    let target = s.add_creature(P2, "Hill Giant Elder", 4, 4).id();
    let mountains = (0..4)
        .map(|_| s.add_basic_land(P0, ManaColor::Red))
        .collect();
    let trap = s
        .add_spell_to_hand_from_oracle(P0, "Inferno Trap", true, INFERNO_TRAP)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 3,
        })
        .id();
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        st.active_player = P1;
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.advance_to_combat();
    let attacks: Vec<_> = attacker_ids
        .iter()
        .map(|&a| (a, AttackTarget::Player(defender)))
        .collect();
    runner
        .declare_attackers(&attacks)
        .expect("P1 declares its attackers");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass priority into the declare-blockers step");
    }
    if runner.waiting_for_kind() == "DeclareBlockers" {
        runner.declare_blockers(&[]).expect("no blocks");
    }
    runner.combat_damage();
    // CR 117.3d: the players pass in turn order until P0 holds priority with
    // an empty stack after combat.
    for _ in 0..4 {
        if runner.state().waiting_for == (WaitingFor::Priority { player: P0 }) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass to P0");
    }
    assert_eq!(
        runner.state().waiting_for,
        WaitingFor::Priority { player: P0 },
        "P0 holds priority after combat"
    );
    assert!(runner.state().stack.is_empty());
    TrapBoard {
        runner,
        trap,
        mountains,
        target,
    }
}

fn tapped_mountains(b: &TrapBoard) -> usize {
    b.mountains
        .iter()
        .filter(|m| b.runner.state().objects[*m].tapped)
        .count()
}

fn cast_trap(b: &mut TrapBoard) {
    let target = b.target;
    b.runner
        .cast(b.trap)
        .target_objects(&[target])
        .accept_optional()
        .resolve();
}

/// CR 118.9 + CR 120.1: two different creatures dealt P0 damage this turn, so
/// the {R} alternative cost is offered — one Mountain is tapped — and the
/// Trap deals 4 damage to the 4/4, which dies.
#[test]
fn inferno_trap_costs_r_after_two_creatures_dealt_you_damage() {
    let mut b = inferno_trap_after_combat(2, P0);
    assert_eq!(b.runner.state().players[0].life, 16, "two 2/2s hit P0");
    cast_trap(&mut b);
    assert_eq!(
        tapped_mountains(&b),
        1,
        "two creatures dealt P0 damage, so only {{R}} is paid"
    );
    assert_eq!(
        b.runner.state().objects[&b.target].zone,
        Zone::Graveyard,
        "4 damage destroys the 4/4"
    );
}

/// Control: one creature dealt P0 damage, so the gate is false and the full
/// {3}{R} is paid.
#[test]
fn inferno_trap_one_creature_pays_the_full_cost() {
    let mut b = inferno_trap_after_combat(1, P0);
    assert_eq!(b.runner.state().players[0].life, 18, "one 2/2 hit P0");
    cast_trap(&mut b);
    assert_eq!(
        tapped_mountains(&b),
        4,
        "one creature is not two or more, so the full {{3}}{{R}} is paid"
    );
    assert_eq!(b.runner.state().objects[&b.target].zone, Zone::Graveyard);
}

/// Control: two creatures dealt damage to ANOTHER player (P2) this turn; P0
/// was dealt none, so the gate reads only damage dealt to the Trap's caster.
#[test]
fn inferno_trap_damage_to_another_player_does_not_count() {
    let mut b = inferno_trap_after_combat(2, P2);
    assert_eq!(b.runner.state().players[0].life, 20, "P0 was not hit");
    assert_eq!(b.runner.state().players[2].life, 16, "P2 was hit twice");
    cast_trap(&mut b);
    assert_eq!(
        tapped_mountains(&b),
        4,
        "damage to P2 does not open P0's alternative cost"
    );
}

// ---------------------------------------------------------------------------
// Cocoon
// ---------------------------------------------------------------------------

const COCOON: &str = "Enchant creature you control\nWhen this Aura enters, tap enchanted creature and put three pupa counters on this Aura.\nEnchanted creature doesn't untap during your untap step if this Aura has a pupa counter on it.\nAt the beginning of your upkeep, remove a pupa counter from this Aura. If you can't, sacrifice it, put a +1/+1 counter on enchanted creature, and that creature gains flying.";

/// Three players, at P0's untap step. Cocoon is attached to P0's tapped 2/2
/// with `pupa` pupa counters; P1 also has a 2/2, which must stay untouched.
/// The runner is left in P0's upkeep, after the untap step has run.
fn cocoon_upkeep(pupa: u32) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 58);
    s.at_phase(Phase::Untap);
    let host = s.add_creature(P0, "Larva Bear", 2, 2).id();
    let bystander = s.add_creature(P1, "Bystander Bear", 2, 2).id();
    let cocoon = s
        .add_creature(P0, "Cocoon", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["enchant"], COCOON)
        .id();
    s.with_counter(cocoon, CounterType::Generic("pupa".to_string()), pupa);
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&cocoon)
        .unwrap()
        .attached_to = Some(AttachTarget::Object(host));
    runner
        .state_mut()
        .objects
        .get_mut(&host)
        .unwrap()
        .attachments
        .push(cocoon);
    runner.state_mut().objects.get_mut(&host).unwrap().tapped = true;
    runner.state_mut().layers_dirty.mark_full();
    runner.advance_to_upkeep();
    runner.advance_until_stack_empty();
    (runner, cocoon, host, bystander)
}

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or_default()
}

/// CR 122.1 + CR 608.2c + CR 502.3: with a pupa counter on the Aura, the
/// enchanted creature stays tapped through the untap step; the upkeep trigger
/// removes one counter and the "If you can't" rider does nothing: Cocoon
/// stays, the host gets no counter and no flying.
#[test]
fn cocoon_with_a_pupa_counter_only_removes_it() {
    let (runner, cocoon, host, _) = cocoon_upkeep(2);
    assert_eq!(runner.state().phase, Phase::Upkeep);
    assert!(
        runner.state().objects[&host].tapped,
        "the Aura's pupa counter keeps the creature tapped"
    );
    let aura = &runner.state().objects[&cocoon];
    assert_eq!(aura.zone, Zone::Battlefield, "Cocoon stays");
    assert_eq!(
        aura.counters
            .get(&CounterType::Generic("pupa".to_string()))
            .copied(),
        Some(1),
        "one pupa counter is removed"
    );
    assert_eq!(plus_counters(&runner, host), 0);
    assert!(!runner.state().objects[&host].has_keyword(&Keyword::Flying));
}

/// CR 608.2c + CR 113.7a: with no pupa counter left, the removal can't be
/// done, so Cocoon is sacrificed and the creature it enchanted (as it last
/// existed) gets a +1/+1 counter and flying. The other player's creature is
/// untouched.
#[test]
fn cocoon_without_pupa_counters_hatches_its_creature() {
    let (runner, cocoon, host, bystander) = cocoon_upkeep(0);
    assert_eq!(runner.state().phase, Phase::Upkeep);
    assert!(
        !runner.state().objects[&host].tapped,
        "with no pupa counter on the Aura the creature untaps"
    );
    assert_eq!(
        runner.state().objects[&cocoon].zone,
        Zone::Graveyard,
        "Cocoon is sacrificed"
    );
    assert_eq!(plus_counters(&runner, host), 1, "the host gets +1/+1");
    assert!(
        runner.state().objects[&host].has_keyword(&Keyword::Flying),
        "the host gains flying"
    );
    assert_eq!(plus_counters(&runner, bystander), 0);
    assert!(!runner.state().objects[&bystander].has_keyword(&Keyword::Flying));
}

// ---------------------------------------------------------------------------
// Halls of Mist
// ---------------------------------------------------------------------------

const HALLS_OF_MIST: &str = "Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nCreatures that attacked during their controller's last turn can't attack.";

/// Three players. P0 controls Halls of Mist; P1 (the active player) controls
/// `veteran`, which attacked during P1's last turn, and `rookie`, which did
/// not — though the attack history of P2's last turn lists `rookie`, a turn
/// that was not its controller's.
fn halls_of_mist_board() -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 58);
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Halls of Mist", HALLS_OF_MIST);
    let veteran = s.add_creature(P1, "Veteran", 2, 2).id();
    let rookie = s.add_creature(P1, "Rookie", 2, 2).id();
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        st.active_player = P1;
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
        // CR 508.1a: the attack history the cleanup snapshot records for each
        // player's most recent turn.
        st.creatures_attacked_last_turn
            .insert(P1, [veteran].into_iter().collect());
        st.creatures_attacked_last_turn
            .insert(P2, [rookie].into_iter().collect());
    }
    runner.advance_to_combat();
    (runner, veteran, rookie)
}

/// CR 508.1a + CR 508.1c: the creature that attacked during its controller's
/// last turn can't be declared as an attacker.
#[test]
fn halls_of_mist_stops_last_turns_attacker() {
    let (mut runner, veteran, _) = halls_of_mist_board();
    assert!(
        runner
            .declare_attackers(&[(veteran, AttackTarget::Player(P0))])
            .is_err(),
        "Veteran attacked during P1's last turn, so it can't attack"
    );
}

/// Control: a creature that didn't attack during its controller's last turn
/// attacks freely, even though another player's last turn lists it.
#[test]
fn halls_of_mist_lets_other_creatures_attack() {
    let (mut runner, _, rookie) = halls_of_mist_board();
    runner
        .declare_attackers(&[(rookie, AttackTarget::Player(P0))])
        .expect("Rookie did not attack during P1's last turn");
    assert!(runner.state().objects[&rookie].tapped, "Rookie attacked");
}

// ---------------------------------------------------------------------------
// Jötun Grunt
// ---------------------------------------------------------------------------

// Verbatim Oracle text (Scryfall).
const JOTUN_GRUNT: &str = "Cumulative upkeep\u{2014}Put two cards from a single graveyard on the bottom of their owner's library. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)";

/// Jötun Grunt under P0 with `age` age counters already on it, run to the
/// cumulative upkeep prompt (the trigger adds one more). `graveyards` fills the
/// three graveyards first and returns what it made.
fn jotun_grunt_at_upkeep(
    age: u32,
    graveyards: impl FnOnce(&mut GameScenario) -> Vec<ObjectId>,
) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 58);
    sc.at_phase(Phase::Untap);
    sc.with_library_top(P0, &["Own A", "Own B"]);
    sc.with_library_top(P1, &["Left A", "Left B"]);
    sc.with_library_top(P2, &["Right A", "Right B"]);
    let cards = graveyards(&mut sc);
    let grunt = sc
        .add_creature_from_oracle(P0, "J\u{f6}tun Grunt", 4, 4, JOTUN_GRUNT)
        .id();
    if age > 0 {
        sc.with_counter(grunt, CounterType::Age, age);
    }
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.resolve_top();
    (runner, grunt, cards)
}

/// P0's chosen-object cost prompt: the offered cards and how many are chosen.
fn grunt_prompt(runner: &GameRunner, legs: u32) -> (Vec<ObjectId>, usize) {
    match &runner.state().waiting_for {
        WaitingFor::PayCost {
            player,
            kind: PayCostKind::EffectOnChosen {
                chosen, legs: owed, ..
            },
            choices,
            ..
        } if *player == P0 && *owed == legs => (choices.clone(), chosen.len()),
        other => panic!("expected P0's graveyard-card cost prompt, got {other:?}"),
    }
}

fn sorted(mut ids: Vec<ObjectId>) -> Vec<ObjectId> {
    ids.sort();
    ids
}

/// CR 702.24a + CR 118.3 + CR 400.3: one age counter asks for two cards from a
/// single graveyard. P0's own graveyard holds one card, so it can't give the
/// pair; P1's holds two. Only P1's cards are offered, the second choice stays
/// in P1's graveyard, and both go to the bottom of P1's library.
#[test]
fn jotun_grunt_takes_both_cards_from_one_graveyard() {
    let (mut runner, grunt, cards) = jotun_grunt_at_upkeep(0, |sc| {
        vec![
            sc.add_creature_to_graveyard(P0, "Lone Bear", 2, 2).id(),
            sc.add_creature_to_graveyard(P1, "Left Elf", 1, 1).id(),
            sc.add_creature_to_graveyard(P1, "Left Orc", 2, 1).id(),
            sc.add_creature_to_graveyard(P2, "Right Goblin", 1, 1).id(),
        ]
    });
    let (lone, left_elf, left_orc, right) = (cards[0], cards[1], cards[2], cards[3]);
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { player, .. } if player == P0
        ),
        "reach: P0 is asked to pay; got {:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("P1's graveyard holds a pair");
    let (options, chosen) = grunt_prompt(&runner, 2);
    assert_eq!(chosen, 0);
    assert_eq!(
        sorted(options),
        sorted(vec![left_elf, left_orc]),
        "only a graveyard with two cards can give the pair"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![left_elf],
        })
        .expect("choose the first card");
    let (options, chosen) = grunt_prompt(&runner, 2);
    assert_eq!(chosen, 1);
    assert_eq!(options, vec![left_orc], "the second card shares the owner");
    runner
        .act(GameAction::SelectCards {
            cards: vec![left_orc],
        })
        .expect("choose the second card");
    runner.advance_until_stack_empty();

    let state = runner.state();
    assert_eq!(state.objects[&grunt].zone, Zone::Battlefield);
    let bottom: Vec<ObjectId> = state.players[1]
        .library
        .iter()
        .rev()
        .take(2)
        .copied()
        .collect();
    assert_eq!(sorted(bottom), sorted(vec![left_elf, left_orc]));
    assert_eq!(state.objects[&lone].zone, Zone::Graveyard);
    assert_eq!(state.objects[&right].zone, Zone::Graveyard);
}

/// CR 702.24a: each age counter is its own instruction, so two counters may
/// take their pairs from different graveyards — one pair from P1, one from P2.
#[test]
fn jotun_grunt_pairs_may_come_from_different_graveyards() {
    let (mut runner, grunt, cards) = jotun_grunt_at_upkeep(1, |sc| {
        vec![
            sc.add_creature_to_graveyard(P1, "Left Elf", 1, 1).id(),
            sc.add_creature_to_graveyard(P1, "Left Orc", 2, 1).id(),
            sc.add_creature_to_graveyard(P2, "Right Goblin", 1, 1).id(),
            sc.add_creature_to_graveyard(P2, "Right Troll", 3, 3).id(),
        ]
    });
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("two graveyards hold a pair each");
    for (index, card) in [cards[0], cards[1], cards[2], cards[3]]
        .into_iter()
        .enumerate()
    {
        let (options, chosen) = grunt_prompt(&runner, 4);
        assert_eq!(chosen, index);
        assert!(
            options.contains(&card),
            "{card:?} is offered at choice {index}"
        );
        if index == 1 {
            assert_eq!(
                options,
                vec![card],
                "the first pair stays in P1's graveyard"
            );
        }
        runner
            .act(GameAction::SelectCards { cards: vec![card] })
            .expect("choose the card");
    }
    runner.advance_until_stack_empty();

    let state = runner.state();
    assert_eq!(state.objects[&grunt].zone, Zone::Battlefield);
    for card in &cards {
        assert_eq!(state.objects[card].zone, Zone::Library);
    }
}

/// Control: three graveyards with one card each hold no pair from a single
/// graveyard, so the cost can't be paid and Jötun Grunt is sacrificed; the
/// cards stay where they are.
#[test]
fn jotun_grunt_without_a_pair_in_one_graveyard_is_sacrificed() {
    let (mut runner, grunt, cards) = jotun_grunt_at_upkeep(0, |sc| {
        vec![
            sc.add_creature_to_graveyard(P0, "Lone Bear", 2, 2).id(),
            sc.add_creature_to_graveyard(P1, "Left Elf", 1, 1).id(),
            sc.add_creature_to_graveyard(P2, "Right Goblin", 1, 1).id(),
        ]
    });
    runner.advance_until_stack_empty();
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { .. } | WaitingFor::PayCost { .. }
        ),
        "no payment is offered; got {:?}",
        runner.state().waiting_for
    );
    assert_eq!(runner.state().objects[&grunt].zone, Zone::Graveyard);
    for card in &cards {
        assert_eq!(runner.state().objects[card].zone, Zone::Graveyard);
    }
}
