//! Cobertura 30/12, faixa D, bloco dan2: "cada jogador", jogador sorteado ou
//! encantado, restrições de combate e de desvirar, e divisão entre alvos. Cada
//! teste joga a carta pelo motor com o texto Oracle verbatim.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{GameRng, GameState, RandomDraw, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use rand::Rng;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn generic(n: u32) -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: n,
    }
}

fn give_mana(runner: &mut GameRunner, player: PlayerId, mana: ManaType, n: usize) {
    let pool = &mut runner.state_mut().players[player.0 as usize].mana_pool;
    for _ in 0..n {
        pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
    }
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.life(player)
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
}

/// Passes priority until the stack is empty, answering every other prompt with
/// `answer`, which panics on a prompt the test does not expect.
fn drive(runner: &mut GameRunner, mut answer: impl FnMut(&GameState, &WaitingFor) -> GameAction) {
    for _ in 0..200 {
        let waiting = runner.state().waiting_for.clone();
        let action = match &waiting {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => answer(runner.state(), other),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

fn settle(runner: &mut GameRunner) {
    drive(runner, |_, waiting| panic!("unexpected prompt {waiting:?}"));
}

/// The player answering a target prompt and the targets legal for its slot.
fn target_prompt(waiting: &WaitingFor) -> (PlayerId, Vec<TargetRef>) {
    match waiting {
        WaitingFor::TargetSelection {
            player, selection, ..
        }
        | WaitingFor::TriggerTargetSelection {
            player, selection, ..
        } => (*player, selection.current_legal_targets.to_vec()),
        other => panic!("expected a target prompt, got {other:?}"),
    }
}

fn choose(target: TargetRef) -> GameAction {
    GameAction::ChooseTarget {
        target: Some(target),
    }
}

fn sorted(mut targets: Vec<TargetRef>) -> Vec<TargetRef> {
    targets.sort_by_key(|t| format!("{t:?}"));
    targets
}

fn objects(ids: &[ObjectId]) -> Vec<TargetRef> {
    sorted(ids.iter().copied().map(TargetRef::Object).collect())
}

// ---------------------------------------------------------------------------
// The Dalek Emperor
// ---------------------------------------------------------------------------

const DALEK_EMPEROR: &str = "Affinity for Daleks (This spell costs {1} less to cast for each Dalek you control.)\nOther Daleks you control have haste.\nAt the beginning of combat on your turn, each opponent faces a villainous choice — That player sacrifices a creature of their choice, or you create a 3/3 black Dalek artifact creature token with menace.";

fn tokens_of(state: &GameState, player: PlayerId, name: &str) -> Vec<ObjectId> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            let o = &state.objects[id];
            o.is_token && o.controller == player && o.name == name
        })
        .collect()
}

/// CR 701.55d: each opponent makes their own choice in APNAP order. P1 sacrifices
/// one of their two creatures; P2 gives P0 a Dalek token.
#[test]
fn the_dalek_emperor_each_opponent_makes_their_own_choice() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "The Dalek Emperor", 6, 6, DALEK_EMPEROR)
        .with_subtypes(vec!["Dalek"]);
    let mine = s.add_creature(P0, "P0 Bear", 2, 2).id();
    let p1 = [
        s.add_creature(P1, "P1 Bear", 2, 2).id(),
        s.add_creature(P1, "P1 Giant", 4, 4).id(),
    ];
    let p2 = s.add_creature(P2, "P2 Bear", 2, 2).id();
    let mut runner = s.build();
    runner.advance_to_phase(Phase::BeginCombat);
    let mut faced = Vec::new();
    let mut sacrificed_by = None;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ChooseOneOfBranch { player, .. } => {
            faced.push(*player);
            GameAction::ChooseBranch {
                index: usize::from(*player == P2),
            }
        }
        WaitingFor::EffectZoneChoice { player, cards, .. } => {
            sacrificed_by = Some(*player);
            assert_eq!(cards, &p1.to_vec());
            GameAction::SelectCards { cards: vec![p1[0]] }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    assert_eq!(faced, vec![P1, P2]);
    assert_eq!(sacrificed_by, Some(P1));
    assert_eq!(zone(&runner, p1[0]), Zone::Graveyard);
    for kept in [mine, p1[1], p2] {
        assert_eq!(zone(&runner, kept), Zone::Battlefield);
    }
    let tokens = tokens_of(runner.state(), P0, "Dalek");
    assert_eq!(tokens.len(), 1);
    assert!(runner.state().objects[&tokens[0]]
        .keywords
        .contains(&engine::types::keywords::Keyword::Haste));
}

// ---------------------------------------------------------------------------
// The Curse of Fenric
// ---------------------------------------------------------------------------

const FENRIC: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — For each player, destroy up to one target creature that player controls. For each creature destroyed this way, its controller creates a 3/3 green Mutant creature token with deathtouch.\nII — Target nontoken creature becomes a 6/6 legendary Horror creature named Fenric and loses all abilities.\nIII — Target Mutant fights another target creature named Fenric.";

/// CR 115.1 + CR 608.2c: one optional target per player. Only the creatures that
/// were destroyed give their own controllers a Mutant: P1's is indestructible.
#[test]
fn the_curse_of_fenric_pays_each_destroyed_creatures_controller() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let creatures = [
        s.add_creature(P0, "P0 Bear", 2, 2).id(),
        s.add_creature(P1, "P1 Rock", 2, 2).indestructible().id(),
        s.add_creature(P2, "P2 Bear", 2, 2).id(),
    ];
    let saga = s
        .add_spell_to_hand(P0, "The Curse of Fenric", false)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .with_mana_cost(generic(0))
        .from_oracle_text(FENRIC)
        .id();
    let mut runner = s.build();
    cast(&mut runner, saga);
    let mut slot = 0;
    drive(&mut runner, |_, waiting| {
        let (player, legal) = target_prompt(waiting);
        assert_eq!(player, P0);
        assert_eq!(legal, objects(&[creatures[slot]]));
        slot += 1;
        choose(TargetRef::Object(creatures[slot - 1]))
    });
    assert_eq!(slot, 3);
    assert_eq!(
        creatures.map(|id| zone(&runner, id)),
        [Zone::Graveyard, Zone::Battlefield, Zone::Graveyard]
    );
    assert_eq!(
        [P0, P1, P2].map(|p| tokens_of(runner.state(), p, "Mutant").len()),
        [1, 0, 1]
    );
}

// ---------------------------------------------------------------------------
// Vial Smasher the Fierce
// ---------------------------------------------------------------------------

const VIAL_SMASHER: &str = "Whenever you cast your first spell each turn, choose an opponent at random. Vial Smasher deals damage equal to that spell's mana value to that player or a planeswalker that player controls.\nPartner (You can have two commanders if both have partner.)";

/// CR 608.2d + CR 120.3c: P0 casts a three-drop. Each player controls `walkers`
/// planeswalkers with 5 loyalty. Once an opponent has been chosen at random, P0
/// picks that player or, `at_walker`, the last of THEIR planeswalkers. Returns the
/// opponent, read from what was damaged, and whether P0 was asked.
fn vial_smasher(seed: u64, walkers: usize, at_walker: bool) -> (PlayerId, bool) {
    let mut s = GameScenario::new_n_player(3, seed);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Vial Smasher the Fierce", 2, 3, VIAL_SMASHER);
    let walkers: Vec<Vec<ObjectId>> = [P0, P1, P2]
        .iter()
        .map(|p| {
            (0..walkers)
                .map(|_| {
                    s.add_planeswalker_from_oracle(
                        *p,
                        "Walker",
                        "Jace",
                        5,
                        "[+1]: You gain 1 life.",
                    )
                    .id()
                })
                .collect()
        })
        .collect();
    let spell = s
        .add_creature_to_hand(P0, "Three Drop", 1, 1)
        .with_mana_cost(generic(3))
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, P0, ManaType::Colorless, 3);
    cast(&mut runner, spell);
    let mut asked = false;
    let mut offered = Vec::new();
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ChooseOneOfBranch { player, .. } => {
            assert_eq!(*player, P0, "the ability's controller picks the recipient");
            asked = true;
            GameAction::ChooseBranch {
                index: usize::from(at_walker),
            }
        }
        WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
            assert_eq!(*player, P0);
            offered = cards.clone();
            GameAction::SelectCards {
                cards: vec![*cards.last().expect("a planeswalker")],
            }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    let loyalty = |id: &ObjectId| runner.state().objects[id].loyalty.unwrap();
    let hit: Vec<PlayerId> = [P0, P1, P2]
        .into_iter()
        .filter(|p| {
            life(&runner, *p) == 17 || walkers[p.0 as usize].iter().any(|w| loyalty(w) == 2)
        })
        .collect();
    let [opponent] = hit[..] else {
        panic!("one player or planeswalker takes 3, got {hit:?}");
    };
    if at_walker {
        offered.sort();
        assert_eq!(offered, walkers[opponent.0 as usize]);
    }
    for p in [P0, P1, P2] {
        let to_player = p == opponent && !at_walker;
        assert_eq!(life(&runner, p), if to_player { 17 } else { 20 });
        for w in &walkers[p.0 as usize] {
            let to_walker = at_walker && Some(w) == walkers[opponent.0 as usize].last();
            assert_eq!(loyalty(w), if to_walker { 2 } else { 5 });
        }
    }
    (opponent, asked)
}

#[test]
fn vial_smasher_offers_the_random_opponent_or_their_planeswalker() {
    let mut chosen: Vec<PlayerId> = (1..12)
        .map(|seed| {
            let (opponent, asked) = vial_smasher(seed, 2, seed % 2 == 0);
            assert!(asked);
            opponent
        })
        .collect();
    chosen.sort();
    chosen.dedup();
    assert_eq!(chosen, vec![P1, P2], "either opponent can be chosen");
}

/// CR 608.2d: with no planeswalker to choose there is no choice to make.
#[test]
fn vial_smasher_without_planeswalkers_just_hits_the_opponent() {
    for seed in 1..4 {
        assert!(!vial_smasher(seed, 0, false).1);
    }
}

const PIERCED_HEART: &str = "Enchant player\nAt the beginning of enchanted player's upkeep, this Aura deals 1 damage to that player or a planeswalker that player controls.";

/// Curse of the Pierced Heart is the same instruction about the enchanted player.
#[test]
fn curse_of_the_pierced_heart_offers_the_enchanted_player_or_their_planeswalker() {
    assert_eq!(pierced_heart(0), ([5, 5, 5], [20, 19, 20]));
    assert_eq!(pierced_heart(1), ([5, 4, 5], [20, 20, 20]));
}

fn pierced_heart(branch: usize) -> ([u32; 3], [i32; 3]) {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        s.with_library_top(p, &["A", "B", "C"]);
    }
    let curse = s
        .add_enchantment_from_oracle(P0, "Curse of the Pierced Heart", PIERCED_HEART)
        .with_subtypes(vec!["Aura", "Curse"])
        .id();
    let walkers = [P0, P1, P2].map(|p| {
        s.add_planeswalker_from_oracle(p, "Walker", "Jace", 5, "[+1]: You gain 1 life.")
            .id()
    });
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&curse)
        .unwrap()
        .attached_to = Some(engine::game::game_object::AttachTarget::Player(P1));
    for _ in 0..200 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseOneOfBranch { player, .. } => {
                assert_eq!(player, P0);
                break;
            }
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("no attack");
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    act(&mut runner, GameAction::ChooseBranch { index: branch });
    settle(&mut runner);
    (
        walkers.map(|w| runner.state().objects[&w].loyalty.unwrap()),
        [P0, P1, P2].map(|p| life(&runner, p)),
    )
}

// ---------------------------------------------------------------------------
// Maddening Hex
// ---------------------------------------------------------------------------

const MADDENING_HEX: &str = "Enchant player\nWhenever enchanted player casts a noncreature spell, roll a d6. This Aura deals damage to that player equal to the result. Then attach this Aura to another one of your opponents chosen at random.";

/// CR 303.4 + CR 701.3a: P1, enchanted, casts a noncreature spell. The Aura moves
/// to a different opponent of its controller. Returns the player it ends up on.
fn maddening_hex(players: u8, seed: u64) -> PlayerId {
    let mut s = GameScenario::new_n_player(players, seed);
    s.at_phase(Phase::PreCombatMain);
    let hex = s
        .add_enchantment_from_oracle(P0, "Maddening Hex", MADDENING_HEX)
        .with_subtypes(vec!["Aura", "Curse"])
        .id();
    let spell = s
        .add_spell_to_hand_from_oracle(P1, "Quick Study", true, "You gain 0 life.")
        .with_mana_cost(generic(0))
        .id();
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&hex)
        .unwrap()
        .attached_to = Some(engine::game::game_object::AttachTarget::Player(P1));
    act(&mut runner, GameAction::PassPriority);
    cast(&mut runner, spell);
    settle(&mut runner);
    assert!((14..=19).contains(&life(&runner, P1)));
    assert_eq!(zone(&runner, hex), Zone::Battlefield);
    match runner.state().objects[&hex].attached_to {
        Some(engine::game::game_object::AttachTarget::Player(p)) => p,
        other => panic!("attached to {other:?}"),
    }
}

#[test]
fn maddening_hex_moves_to_another_opponent_of_its_controller() {
    let mut hosts: Vec<PlayerId> = (1..16).map(|seed| maddening_hex(4, seed)).collect();
    hosts.sort();
    hosts.dedup();
    assert_eq!(hosts, vec![P2, PlayerId(3)]);
}

/// CR 609.3: with a single opponent there is nobody to move to, so it stays.
#[test]
fn maddening_hex_stays_on_an_only_opponent() {
    assert_eq!(maddening_hex(2, 1), P1);
}

// ---------------------------------------------------------------------------
// Sizzling Soloist
// ---------------------------------------------------------------------------

const SIZZLING_SOLOIST: &str = "Alliance — Whenever another creature you control enters, target creature an opponent controls can't block this turn. If this is the second time this ability has resolved this turn, that creature attacks during its controller's next combat phase if able.";

/// Passes priority and answers combat declarations with nothing until it is the
/// declare-attackers step of `player`'s next turn.
fn to_attack_declaration(runner: &mut GameRunner, wanted: PlayerId) {
    for _ in 0..400 {
        let waiting = runner.state().waiting_for.clone();
        match &waiting {
            WaitingFor::DeclareAttackers { player, .. } if *player == wanted => return,
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("no attack");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no block");
            }
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("never reached the attack declaration of {wanted:?}");
}

/// CR 508.1d: `entries` creatures enter under P0, each time aimed at P2's creature.
/// Returns whether P2 may decline to attack with it in P2's next combat.
fn sizzling_soloist(entries: usize) -> bool {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        s.with_library_top(p, &["A", "B", "C", "D", "E"]);
    }
    s.add_creature_from_oracle(P0, "Sizzling Soloist", 3, 2, SIZZLING_SOLOIST);
    let bear = s.add_creature(P2, "P2 Bear", 2, 2).id();
    let spells: Vec<ObjectId> = (0..entries)
        .map(|_| {
            s.add_creature_to_hand(P0, "Extra", 1, 1)
                .with_mana_cost(generic(0))
                .id()
        })
        .collect();
    let mut runner = s.build();
    for spell in spells {
        cast(&mut runner, spell);
        drive(&mut runner, |_, waiting| {
            assert_eq!(target_prompt(waiting).1, objects(&[bear]));
            choose(TargetRef::Object(bear))
        });
    }
    to_attack_declaration(&mut runner, P2);
    let declined = runner.declare_attackers(&[]).is_ok();
    if !declined {
        runner
            .declare_attackers(&[(bear, AttackTarget::Player(P0))])
            .expect("the bear attacks");
    }
    declined
}

#[test]
fn sizzling_soloist_second_resolution_forces_the_attack() {
    assert!(!sizzling_soloist(2), "it must attack in P2's next combat");
}

#[test]
fn sizzling_soloist_first_resolution_forces_nothing() {
    assert!(sizzling_soloist(1));
}

// ---------------------------------------------------------------------------
// War Cadence
// ---------------------------------------------------------------------------

const WAR_CADENCE: &str = "{X}{R}: This turn, creatures can't block unless their controller pays {X} for each blocking creature they control.";

/// CR 509.1c + CR 509.1d: P0 activates with X = 1 in their own turn and then in
/// P1's; the player declaring blockers pays {1} for each, whoever controls War
/// Cadence. Returns the cost asked for `blocks` blockers, if any.
fn war_cadence(own_turn: bool, blocks: usize) -> Option<ManaCost> {
    let (attacking, defending) = if own_turn { (P0, P1) } else { (P1, P0) };
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        s.with_library_top(p, &["A", "B", "C", "D", "E"]);
    }
    let cadence = s
        .add_enchantment_from_oracle(P0, "War Cadence", WAR_CADENCE)
        .id();
    let attacker = s.add_creature(attacking, "Attacker", 2, 5).id();
    let blockers: Vec<ObjectId> = (0..2)
        .map(|_| s.add_creature(defending, "Blocker", 1, 5).id())
        .collect();
    let mut runner = s.build();
    to_attack_declaration(&mut runner, attacking);
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(defending))])
        .expect("attack");
    while !matches!(runner.state().waiting_for, WaitingFor::Priority { player, .. } if player == P0)
    {
        act(&mut runner, GameAction::PassPriority);
    }
    give_mana(&mut runner, P0, ManaType::Red, 2);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: cadence,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 1 },
        other => panic!("unexpected prompt {other:?}"),
    });
    while matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
        act(&mut runner, GameAction::PassPriority);
    }
    give_mana(&mut runner, defending, ManaType::Colorless, blocks);
    let assignments: Vec<_> = blockers[..blocks].iter().map(|b| (*b, attacker)).collect();
    runner.declare_blockers(&assignments).expect("blocks");
    match runner.state().waiting_for.clone() {
        WaitingFor::CombatTaxPayment {
            player, total_cost, ..
        } => {
            assert_eq!(player, defending);
            Some(total_cost)
        }
        _ => None,
    }
}

#[test]
fn war_cadence_taxes_every_players_blockers() {
    assert_eq!(war_cadence(true, 2), Some(generic(2)));
    assert_eq!(war_cadence(false, 1), Some(generic(1)));
    assert_eq!(war_cadence(false, 2), Some(generic(2)));
    assert_eq!(war_cadence(false, 0), None);
}

// ---------------------------------------------------------------------------
// Pollen Lullaby
// ---------------------------------------------------------------------------

const POLLEN_LULLABY: &str = "Prevent all combat damage that would be dealt this turn. Clash with an opponent. If you win, creatures that player controls don't untap during the player's next untap step. (Each clashing player reveals the top card of their library, then puts that card on their choice of the top or bottom. A player wins if their card had a greater mana value.)";

/// CR 701.30b + CR 502.3: P0 clashes with P2. Every player has a tapped creature.
/// Returns, for each player, whether that creature untaps in their next untap step.
fn pollen_lullaby(p0_wins: bool) -> [bool; 3] {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        s.with_library_top(p, &["A", "B", "C", "D", "E", "F"]);
    }
    s.add_creature_to_library_top(P0, "P0 Top", 1, 1)
        .with_mana_cost(generic(if p0_wins { 5 } else { 1 }));
    s.add_creature_to_library_top(P2, "P2 Top", 1, 1)
        .with_mana_cost(generic(3));
    let creatures = [P0, P1, P2].map(|p| s.add_creature(p, "Tapped", 2, 2).id());
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Pollen Lullaby", true, POLLEN_LULLABY)
        .with_mana_cost(generic(0))
        .id();
    let mut runner = s.build();
    for id in creatures {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    cast(&mut runner, spell);
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ClashChooseOpponent {
            player, candidates, ..
        } => {
            assert_eq!((*player, candidates), (P0, &vec![P1, P2]));
            GameAction::ChooseClashOpponent { opponent: P2 }
        }
        WaitingFor::ClashCardPlacement { .. } => GameAction::ChooseTopOrBottom { top: true },
        other => panic!("unexpected prompt {other:?}"),
    });
    let mut untapped = [false; 3];
    for turn in [P1, P2, P0] {
        to_main_phase_of(&mut runner, turn);
        untapped[turn.0 as usize] = !runner.state().objects[&creatures[turn.0 as usize]].tapped;
    }
    // The effect lasts for one untap step only.
    to_main_phase_of(&mut runner, P1);
    to_main_phase_of(&mut runner, P2);
    assert!(!runner.state().objects[&creatures[2]].tapped);
    untapped
}

/// Advances to `player`'s next precombat main phase, declining every combat.
fn to_main_phase_of(runner: &mut GameRunner, player: PlayerId) {
    let from = runner.state().turn_number;
    for _ in 0..400 {
        let state = runner.state();
        if state.turn_number > from
            && state.active_player == player
            && state.phase == Phase::PreCombatMain
        {
            return;
        }
        let waiting = state.waiting_for.clone();
        match &waiting {
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("no attack");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no block");
            }
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("never reached {player:?}'s main phase");
}

#[test]
fn pollen_lullaby_keeps_the_clashed_opponents_creatures_tapped() {
    assert_eq!(pollen_lullaby(true), [true, true, false]);
}

#[test]
fn pollen_lullaby_lost_clash_changes_nothing() {
    assert_eq!(pollen_lullaby(false), [true, true, true]);
}

// ---------------------------------------------------------------------------
// Mogg Assassin
// ---------------------------------------------------------------------------

const MOGG_ASSASSIN: &str = "{T}: You choose target creature an opponent controls, and that opponent chooses target creature. Flip a coin. If you win the flip, destroy the creature you chose. If you lose the flip, destroy the creature your opponent chose.";

fn pin_flip(runner: &mut GameRunner, won: bool) {
    let seed = (0..100_000)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            rng.draw(RandomDraw::Outcome).random_bool(0.5) == won
        })
        .expect("a seed with that flip");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
}

/// CR 601.2c: P0 announces P2's Bear first, then P2, its controller, announces
/// P0's Giant. Nobody else is asked. Returns whether each creature survived the
/// flip: P2's Bear, P0's Giant, P1's and P2's bystanders.
fn mogg_assassin(won: bool) -> [bool; 4] {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let assassin = s
        .add_creature_from_oracle(P0, "Mogg Assassin", 2, 1, MOGG_ASSASSIN)
        .id();
    let bear = s.add_creature(P2, "P2 Bear", 2, 2).id();
    let giant = s.add_creature(P0, "P0 Giant", 4, 4).id();
    let bystanders = [P1, P2].map(|p| s.add_creature(p, "Bystander", 1, 1).id());
    let mut runner = s.build();
    pin_flip(&mut runner, won);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: assassin,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    let mut choosers = Vec::new();
    drive(&mut runner, |_, waiting| {
        let (player, legal) = target_prompt(waiting);
        choosers.push(player);
        if player == P0 {
            assert_eq!(
                sorted(legal),
                objects(&[bear, bystanders[0], bystanders[1]])
            );
            choose(TargetRef::Object(bear))
        } else {
            assert!(legal.contains(&TargetRef::Object(giant)));
            choose(TargetRef::Object(giant))
        }
    });
    assert_eq!(choosers, vec![P0, P2]);
    [bear, giant, bystanders[0], bystanders[1]].map(|id| zone(&runner, id) == Zone::Battlefield)
}

#[test]
fn mogg_assassin_destroys_your_choice_or_your_opponents() {
    assert_eq!(mogg_assassin(true), [false, true, true, true]);
    assert_eq!(mogg_assassin(false), [true, false, true, true]);
}

// ---------------------------------------------------------------------------
// Angel of Salvation
// ---------------------------------------------------------------------------

const ANGEL_OF_SALVATION: &str = "Flash; convoke (Your creatures can help cast this spell. Each creature you tap while casting this spell pays for {1} or one mana of that creature's color.)\nFlying\nWhen this creature enters, prevent the next 5 damage that would be dealt this turn to any number of targets, divided as you choose.";

fn damage_spell(s: &mut GameScenario, amount: u32) -> ObjectId {
    s.add_spell_to_hand_from_oracle(
        P1,
        "Test Bolt",
        true,
        &format!("Test Bolt deals {amount} damage to any target."),
    )
    .with_mana_cost(generic(0))
    .id()
}

/// CR 601.2d + CR 615.7: P0 divides the 5 as 2 to their Bear and 3 to P2. P1 then
/// deals 4 to the Bear (5 toughness), 4 to P2 and 4 to P0, whom nothing protects.
#[test]
fn angel_of_salvation_divides_the_prevention_among_its_targets() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P0, "P0 Bear", 2, 5).id();
    let angel = s
        .add_creature_to_hand_from_oracle(P0, "Angel of Salvation", 5, 5, ANGEL_OF_SALVATION)
        .with_mana_cost(generic(0))
        .id();
    let bolts = [4, 4, 4].map(|n| damage_spell(&mut s, n));
    let mut runner = s.build();
    cast(&mut runner, angel);
    let picks = [TargetRef::Object(bear), TargetRef::Player(P2)];
    let mut picked = 0;
    let mut divided = false;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::DistributeAmong {
            player,
            total,
            targets,
            ..
        } => {
            assert_eq!((*player, *total), (P0, 5));
            assert_eq!(targets, &picks.to_vec());
            divided = true;
            GameAction::DistributeAmong {
                distribution: vec![(picks[0].clone(), 2), (picks[1].clone(), 3)],
            }
        }
        WaitingFor::TriggerTargetSelection { player, .. } => {
            assert_eq!(*player, P0);
            picked += 1;
            GameAction::ChooseTarget {
                target: picks.get(picked - 1).cloned(),
            }
        }
        // Convoke offers P0's untapped creatures even for a free spell.
        WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
        other => panic!("unexpected prompt {other:?}"),
    });
    assert!(divided, "P0 announces the division");
    for (bolt, target) in bolts.into_iter().zip([
        TargetRef::Object(bear),
        TargetRef::Player(P2),
        TargetRef::Player(P0),
    ]) {
        act(&mut runner, GameAction::PassPriority);
        cast(&mut runner, bolt);
        drive(&mut runner, |_, waiting| {
            assert_eq!(target_prompt(waiting).0, P1);
            choose(target.clone())
        });
    }
    assert_eq!(runner.state().objects[&bear].damage_marked, 2);
    assert_eq!([P0, P1, P2].map(|p| life(&runner, p)), [16, 20, 19]);
}

// ---------------------------------------------------------------------------
// Stumpsquall Hydra
// ---------------------------------------------------------------------------

const STUMPSQUALL_HYDRA: &str =
    "When this creature enters, distribute X +1/+1 counters among it and any number of commanders.";

fn p1p1(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 608.2d + CR 115.10a: X = 4. As the trigger resolves P0 may give counters to
/// the Hydra and to any commander on the battlefield, whoever controls it and even
/// with hexproof (nothing is targeted), never to another creature or to a commander
/// elsewhere. `respond` kills the Hydra with the trigger on the stack.
fn stumpsquall_hydra(respond: bool, x: u32) -> (Vec<u32>, bool) {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let mine = s.add_creature(P0, "Mine", 2, 2).commander().id();
    let theirs = s
        .add_creature_from_oracle(P2, "Theirs", 2, 2, "Hexproof")
        .commander()
        .id();
    let plain = s.add_creature(P0, "Plain", 2, 2).id();
    let hydra = s
        .add_creature_to_hand_from_oracle(P0, "Stumpsquall Hydra", 1, 1, STUMPSQUALL_HYDRA)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![engine::types::mana::ManaCostShard::X],
            generic: 0,
        })
        .id();
    let kill = s
        .add_spell_to_hand_from_oracle(P0, "Test Doom", true, "Destroy target creature.")
        .with_mana_cost(generic(0))
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, P0, ManaType::Colorless, x as usize);
    cast(&mut runner, hydra);
    if matches!(runner.state().waiting_for, WaitingFor::ChooseXValue { .. }) {
        act(&mut runner, GameAction::ChooseX { value: x });
    }
    // The Hydra resolves; its trigger goes on the stack.
    while zone(&runner, hydra) != Zone::Battlefield {
        act(&mut runner, GameAction::PassPriority);
    }
    if respond {
        cast(&mut runner, kill);
        act(
            &mut runner,
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(hydra)),
            },
        );
        while zone(&runner, hydra) == Zone::Battlefield {
            act(&mut runner, GameAction::PassPriority);
        }
    }
    let mut recipients = vec![mine, theirs];
    if !respond {
        recipients.push(hydra);
    }
    let mut asked = false;
    drive(&mut runner, |state, waiting| match waiting {
        WaitingFor::DistributeAmong {
            player,
            total,
            targets,
            ..
        } => {
            assert!(state.stack.is_empty(), "chosen as the trigger resolves");
            assert_eq!((*player, *total), (P0, x));
            assert_eq!(sorted(targets.clone()), objects(&recipients));
            asked = true;
            GameAction::DistributeAmong {
                distribution: if respond {
                    vec![(TargetRef::Object(theirs), x)]
                } else {
                    vec![
                        (TargetRef::Object(theirs), 1),
                        (TargetRef::Object(hydra), x - 1),
                    ]
                },
            }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    let counts = [mine, theirs, plain, hydra].map(|id| p1p1(&runner, id));
    (counts.to_vec(), asked)
}

#[test]
fn stumpsquall_hydra_divides_among_itself_and_commanders_on_resolution() {
    assert_eq!(stumpsquall_hydra(false, 4), (vec![0, 1, 0, 3], true));
}

#[test]
fn stumpsquall_hydra_still_divides_after_it_has_left() {
    assert_eq!(stumpsquall_hydra(true, 4), (vec![0, 4, 0, 0], true));
}

#[test]
fn stumpsquall_hydra_with_x_zero_asks_nothing() {
    assert_eq!(stumpsquall_hydra(false, 0), (vec![0, 0, 0, 0], false));
}

// ---------------------------------------------------------------------------
// Wall of Stolen Identity
// ---------------------------------------------------------------------------

const WALL_OF_STOLEN_IDENTITY: &str = "You may have this creature enter as a copy of any creature on the battlefield, except it's a Wall in addition to its other types and has defender. When you do, tap the copied creature and it doesn't untap during its controller's untap step for as long as you control this creature.";

/// CR 603.12 + CR 502.3: P0's Wall copies P2's Bear. The Bear is tapped and stays
/// tapped through P2's untap steps while P0 controls the Wall; the Wall itself and
/// P2's other creature untap as usual. Once the Wall has left, the Bear untaps.
#[test]
fn wall_of_stolen_identity_locks_the_copied_creature() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        s.with_library_top(p, &["A", "B", "C", "D", "E", "F"]);
    }
    let bear = s.add_creature(P2, "P2 Bear", 2, 2).id();
    let other = s.add_creature(P2, "P2 Other", 3, 3).id();
    let wall = s
        .add_creature_to_hand_from_oracle(
            P0,
            "Wall of Stolen Identity",
            0,
            0,
            WALL_OF_STOLEN_IDENTITY,
        )
        .with_mana_cost(generic(0))
        .id();
    let kill = s
        .add_spell_to_hand_from_oracle(P0, "Test Doom", true, "Destroy target creature.")
        .with_mana_cost(generic(0))
        .id();
    let mut runner = s.build();
    cast(&mut runner, wall);
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ReplacementChoice { .. } => GameAction::ChooseReplacement { index: 0 },
        WaitingFor::CopyTargetChoice { player, .. } => {
            assert_eq!(*player, P0);
            choose(TargetRef::Object(bear))
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    let copy = &runner.state().objects[&wall];
    assert_eq!((copy.name.as_str(), copy.power), ("P2 Bear", Some(2)));
    assert!(copy.card_types.subtypes.iter().any(|t| t == "Wall"));
    let tapped = |runner: &GameRunner, id: ObjectId| runner.state().objects[&id].tapped;
    assert!(tapped(&runner, bear), "the copied creature is tapped");
    assert!(!tapped(&runner, wall));
    for id in [other, wall] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    for _ in 0..2 {
        to_main_phase_of(&mut runner, P2);
        assert!(tapped(&runner, bear), "it does not untap");
        assert!(!tapped(&runner, other));
        to_main_phase_of(&mut runner, P0);
        assert!(!tapped(&runner, wall), "the Wall itself untaps");
    }
    cast(&mut runner, kill);
    drive(&mut runner, |_, _| choose(TargetRef::Object(wall)));
    to_main_phase_of(&mut runner, P2);
    assert!(!tapped(&runner, bear), "nothing holds it any more");
}

// ---------------------------------------------------------------------------
// Cards the same instructions reach
// ---------------------------------------------------------------------------

/// War Tax is War Cadence for attacks: P0's own attackers pay it too.
#[test]
fn war_tax_taxes_its_controllers_attackers() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let tax = s
        .add_enchantment_from_oracle(
            P0,
            "War Tax",
            "{X}{U}: This turn, creatures can't attack unless their controller pays {X} for each attacking creature they control.",
        )
        .id();
    let attackers = [P1, P2].map(|p| (s.add_creature(P0, "Attacker", 2, 5).id(), p));
    let mut runner = s.build();
    give_mana(&mut runner, P0, ManaType::Blue, 3);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: tax,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 2 },
        other => panic!("unexpected prompt {other:?}"),
    });
    to_attack_declaration(&mut runner, P0);
    runner
        .declare_attackers(&attackers.map(|(id, p)| (id, AttackTarget::Player(p))))
        .expect("attack");
    match runner.state().waiting_for.clone() {
        WaitingFor::CombatTaxPayment {
            player, total_cost, ..
        } => assert_eq!((player, total_cost), (P0, generic(4))),
        other => panic!("expected the tax, got {other:?}"),
    }
}

/// Remedy and Embolden divide like Angel of Salvation, announced as they are cast.
/// Aimed at one target, that target gets the whole shield and nobody else any.
#[test]
fn remedy_and_embolden_divide_as_they_are_cast() {
    for (name, shield, divided) in [
        ("Remedy", 5, true),
        ("Remedy", 5, false),
        ("Embolden", 4, true),
        ("Embolden", 4, false),
    ] {
        let mut s = GameScenario::new();
        s.at_phase(Phase::PreCombatMain);
        let bear = s.add_creature(P0, "P0 Bear", 2, 9).id();
        let remedy = s
            .add_spell_to_hand_from_oracle(
                P0,
                name,
                true,
                &format!("Prevent the next {shield} damage that would be dealt this turn to any number of targets, divided as you choose."),
            )
            .with_mana_cost(generic(0))
            .id();
        let bolts = [6, 6].map(|n| damage_spell(&mut s, n));
        let mut runner = s.build();
        cast(&mut runner, remedy);
        let mut picks = vec![TargetRef::Object(bear)];
        if divided {
            picks.push(TargetRef::Player(P0));
        }
        let mut next = picks.clone().into_iter();
        drive(&mut runner, |_, waiting| match waiting {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: next.next(),
            },
            WaitingFor::DistributeAmong { total, targets, .. } => {
                assert_eq!((*total, targets), (shield, &picks));
                GameAction::DistributeAmong {
                    distribution: if divided {
                        vec![(picks[0].clone(), 1), (picks[1].clone(), shield - 1)]
                    } else {
                        vec![(picks[0].clone(), shield)]
                    },
                }
            }
            other => panic!("unexpected prompt {other:?}"),
        });
        for (bolt, target) in bolts
            .into_iter()
            .zip([TargetRef::Object(bear), TargetRef::Player(P0)])
        {
            act(&mut runner, GameAction::PassPriority);
            cast(&mut runner, bolt);
            drive(&mut runner, |_, _| choose(target.clone()));
        }
        assert_eq!(
            (
                runner.state().objects[&bear].damage_marked,
                life(&runner, P0)
            ),
            if divided {
                (5, 14 + shield as i32 - 1)
            } else {
                (6 - shield, 14)
            }
        );
    }
}

/// CR 701.30b: Captivating Glance's "that player" is the opponent clashed with.
#[test]
fn captivating_glance_gives_the_creature_to_the_clashed_opponent() {
    for (p0_wins, controller) in [(true, P0), (false, P2)] {
        let mut s = GameScenario::new_n_player(3, 1);
        s.at_phase(Phase::PreCombatMain);
        for p in [P0, P1, P2] {
            s.with_library_top(p, &["A", "B", "C"]);
        }
        s.add_creature_to_library_top(P0, "P0 Top", 1, 1)
            .with_mana_cost(generic(if p0_wins { 5 } else { 1 }));
        s.add_creature_to_library_top(P2, "P2 Top", 1, 1)
            .with_mana_cost(generic(3));
        let bear = s.add_creature(P1, "P1 Bear", 2, 2).id();
        let glance = s
            .add_spell_to_hand(P0, "Captivating Glance", false)
            .as_enchantment()
            .with_subtypes(vec!["Aura"])
            .with_mana_cost(generic(0))
            .from_oracle_text("Enchant creature\nAt the beginning of your end step, clash with an opponent. If you win, gain control of enchanted creature. Otherwise, that player gains control of enchanted creature. (Each clashing player reveals the top card of their library, then puts that card on their choice of the top or bottom. A player wins if their card had a greater mana value.)")
            .id();
        let mut runner = s.build();
        cast(&mut runner, glance);
        drive(&mut runner, |_, _| choose(TargetRef::Object(bear)));
        for _ in 0..100 {
            let waiting = runner.state().waiting_for.clone();
            match waiting {
                WaitingFor::ClashChooseOpponent { .. } => {
                    act(
                        &mut runner,
                        GameAction::ChooseClashOpponent { opponent: P2 },
                    );
                    break;
                }
                WaitingFor::DeclareAttackers { .. } => {
                    runner.declare_attackers(&[]).expect("no attack");
                }
                WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
                other => panic!("unexpected prompt {other:?}"),
            }
        }
        drive(&mut runner, |_, waiting| match waiting {
            WaitingFor::ClashCardPlacement { .. } => GameAction::ChooseTopOrBottom { top: true },
            other => panic!("unexpected prompt {other:?}"),
        });
        assert_eq!(runner.state().objects[&bear].controller, controller);
    }
}
