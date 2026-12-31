//! Cobertura 30/12, faixa D, bloco dan1: cartas em que quem decide, paga ou é
//! afetado é um oponente. Cada teste joga a carta pelo motor com o texto Oracle
//! verbatim, em mesa de três jogadores.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::{GameAction, UnlessCostBranch};
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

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
// Goblin Cadets
// ---------------------------------------------------------------------------

const GOBLIN_CADETS: &str = "Whenever this creature blocks or becomes blocked, target opponent gains control of it. (This removes this creature from combat.)";

/// CR 115.1 + CR 506.4: P0's Cadets become blocked by P1; the ability's
/// controller names either opponent, and that player gains control of them.
#[test]
fn goblin_cadets_blocked_goes_to_the_targeted_opponent() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let cadets = s
        .add_creature_from_oracle(P0, "Goblin Cadets", 2, 1, GOBLIN_CADETS)
        .id();
    let blocker = s.add_creature(P1, "Wall", 0, 5).id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(cadets, AttackTarget::Player(P1))])
        .expect("attack");
    while !matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareBlockers { .. }
    ) {
        act(&mut runner, GameAction::PassPriority);
    }
    runner
        .declare_blockers(&[(blocker, cadets)])
        .expect("block");
    let mut prompts = 0;
    drive(&mut runner, |_, waiting| {
        let (player, legal) = target_prompt(waiting);
        prompts += 1;
        assert_eq!(player, P0, "the ability's controller chooses");
        assert_eq!(
            sorted(legal),
            vec![TargetRef::Player(P1), TargetRef::Player(P2)]
        );
        choose(TargetRef::Player(P2))
    });
    assert_eq!(prompts, 1);
    assert_eq!(runner.state().objects[&cadets].controller, P2);
    assert!(
        !runner
            .state()
            .combat
            .as_ref()
            .is_some_and(|c| c.attackers.iter().any(|a| a.object_id == cadets)),
        "CR 506.4: a permanent whose controller changes is removed from combat"
    );
}

/// CR 109.5: when P1's Cadets block, P1's opponents are P0 and P2.
#[test]
fn goblin_cadets_blocking_go_to_an_opponent_of_their_controller() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let attacker = s.add_creature(P0, "Bear", 2, 2).id();
    let cadets = s
        .add_creature_from_oracle(P1, "Goblin Cadets", 2, 1, GOBLIN_CADETS)
        .id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("attack");
    while !matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareBlockers { .. }
    ) {
        act(&mut runner, GameAction::PassPriority);
    }
    runner
        .declare_blockers(&[(cadets, attacker)])
        .expect("block");
    drive(&mut runner, |_, waiting| {
        let (player, legal) = target_prompt(waiting);
        assert_eq!(player, P1);
        assert_eq!(
            sorted(legal),
            vec![TargetRef::Player(P0), TargetRef::Player(P2)]
        );
        choose(TargetRef::Player(P0))
    });
    assert_eq!(runner.state().objects[&cadets].controller, P0);
}

// ---------------------------------------------------------------------------
// Indulgent Tormentor
// ---------------------------------------------------------------------------

const INDULGENT_TORMENTOR: &str = "Flying\nAt the beginning of your upkeep, draw a card unless target opponent sacrifices a creature of their choice or pays 3 life.";

#[derive(Clone, Copy, PartialEq)]
enum Payment {
    Sacrifice,
    Life,
    Decline,
}

/// P0 controls Indulgent Tormentor and targets P2 in the upkeep. P2 answers with
/// `payment`. Returns (cards P0 drew, P2's life, whether P2's creature lived).
fn indulgent_tormentor(payment: Payment) -> (usize, i32, bool) {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::Untap);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    let mine = s
        .add_creature_from_oracle(P0, "Indulgent Tormentor", 5, 3, INDULGENT_TORMENTOR)
        .id();
    let other = s.add_creature(P1, "P1 Bear", 2, 2).id();
    let theirs = s.add_creature(P2, "P2 Bear", 2, 2).id();
    let mut runner = s.build();
    runner.advance_to_upkeep();
    let before = runner.state().players[0].hand.len();
    let mut asked = false;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::TriggerTargetSelection { player, .. } => {
            assert_eq!(*player, P0);
            assert_eq!(
                sorted(target_prompt(waiting).1),
                vec![TargetRef::Player(P1), TargetRef::Player(P2)]
            );
            choose(TargetRef::Player(P2))
        }
        WaitingFor::UnlessPaymentChooseCost { player, costs, .. } => {
            asked = true;
            assert_eq!(*player, P2, "the targeted opponent decides");
            assert_eq!(costs.len(), 2, "{costs:?}");
            let choice = match payment {
                Payment::Sacrifice => UnlessCostBranch::Pay { index: 0 },
                Payment::Life => UnlessCostBranch::Pay { index: 1 },
                Payment::Decline => UnlessCostBranch::Decline,
            };
            GameAction::ChooseUnlessCostBranch { choice }
        }
        WaitingFor::WardSacrificeChoice {
            player, permanents, ..
        } => {
            assert_eq!(*player, P2);
            assert_eq!(permanents, &vec![theirs]);
            GameAction::SelectCards {
                cards: vec![theirs],
            }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    assert!(asked, "the targeted opponent is asked");
    assert_eq!(zone(&runner, mine), Zone::Battlefield);
    assert_eq!(zone(&runner, other), Zone::Battlefield);
    assert_eq!(life(&runner, P0), 20);
    assert_eq!(life(&runner, P1), 20);
    (
        runner.state().players[0].hand.len() - before,
        life(&runner, P2),
        zone(&runner, theirs) == Zone::Battlefield,
    )
}

/// CR 118.12a: the targeted opponent sacrifices a creature, so no card is drawn.
#[test]
fn indulgent_tormentor_opponent_sacrifices() {
    assert_eq!(indulgent_tormentor(Payment::Sacrifice), (0, 20, false));
}

/// CR 118.12a: "or pays 3 life" is the same opponent's other option.
#[test]
fn indulgent_tormentor_opponent_pays_life() {
    assert_eq!(indulgent_tormentor(Payment::Life), (0, 17, true));
}

#[test]
fn indulgent_tormentor_opponent_declines_and_the_controller_draws() {
    assert_eq!(indulgent_tormentor(Payment::Decline), (1, 20, true));
}

// ---------------------------------------------------------------------------
// Mogis, God of Slaughter
// ---------------------------------------------------------------------------

const MOGIS: &str = "Indestructible\nAs long as your devotion to black and red is less than seven, Mogis isn't a creature.\nAt the beginning of each opponent's upkeep, Mogis deals 2 damage to that player unless they sacrifice a creature of their choice.";

/// P0 controls Mogis; it becomes P1's upkeep. Returns (P1's life, whether P1's
/// creature lived).
fn mogis(sacrifices: bool) -> (i32, bool) {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::End);
    s.add_creature_from_oracle(P0, "Mogis, God of Slaughter", 7, 5, MOGIS);
    let mine = s.add_creature(P0, "P0 Bear", 2, 2).id();
    let theirs = s.add_creature(P1, "P1 Bear", 2, 2).id();
    let third = s.add_creature(P2, "P2 Bear", 2, 2).id();
    let mut runner = s.build();
    runner.advance_to_upkeep();
    assert_eq!(runner.state().active_player, P1);
    let mut asked = false;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::UnlessPayment { player, .. } => {
            asked = true;
            assert_eq!(*player, P1, "the player whose upkeep it is decides");
            GameAction::PayUnlessCost { pay: sacrifices }
        }
        WaitingFor::WardSacrificeChoice {
            player, permanents, ..
        } => {
            assert_eq!(*player, P1);
            assert_eq!(permanents, &vec![theirs]);
            GameAction::SelectCards {
                cards: vec![theirs],
            }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    assert!(asked);
    assert_eq!(zone(&runner, mine), Zone::Battlefield);
    assert_eq!(zone(&runner, third), Zone::Battlefield);
    assert_eq!((life(&runner, P0), life(&runner, P2)), (20, 20));
    (
        life(&runner, P1),
        zone(&runner, theirs) == Zone::Battlefield,
    )
}

#[test]
fn mogis_opponent_sacrifices_and_takes_no_damage() {
    assert_eq!(mogis(true), (20, false));
}

#[test]
fn mogis_opponent_declines_and_takes_two() {
    assert_eq!(mogis(false), (18, true));
}

// ---------------------------------------------------------------------------
// Magus of the Arena
// ---------------------------------------------------------------------------

const MAGUS_OF_THE_ARENA: &str = "{3}, {T}: Tap target creature you control and target creature of an opponent's choice they control. Those creatures fight each other. (Each deals damage equal to its power to the other.)";

/// CR 601.2c + CR 115.1: the ability's controller picks an opponent, who picks
/// one of their own creatures. Both creatures become tapped and fight.
#[test]
fn magus_of_the_arena_opponent_picks_their_own_creature() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let magus = s
        .add_creature_from_oracle(P0, "Magus of the Arena", 5, 5, MAGUS_OF_THE_ARENA)
        .id();
    let mine = s.add_creature(P0, "P0 Beast", 3, 6).id();
    let p1_creature = s.add_creature(P1, "P1 Bear", 2, 2).id();
    let p2_small = s.add_creature(P2, "P2 Bear", 2, 2).id();
    let p2_big = s.add_creature(P2, "P2 Giant", 4, 4).id();
    let mut runner = s.build();
    give_mana(&mut runner, P0, ManaType::Colorless, 3);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: magus,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    let mut slots = Vec::new();
    let mut announcer = false;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ChooseAnnouncingOpponent {
            player, candidates, ..
        } => {
            announcer = true;
            assert_eq!((*player, candidates), (P0, &vec![P1, P2]));
            GameAction::ChooseAnnouncingOpponent { opponent: P2 }
        }
        _ => {
            let (player, legal) = target_prompt(waiting);
            slots.push((player, sorted(legal)));
            choose(TargetRef::Object(if slots.len() == 1 {
                mine
            } else {
                p2_big
            }))
        }
    });
    assert!(announcer);
    assert_eq!(
        slots,
        vec![
            (P0, objects(&[magus, mine])),
            (P2, objects(&[p2_small, p2_big]))
        ]
    );
    let state = runner.state();
    assert!(state.objects[&mine].tapped && state.objects[&p2_big].tapped);
    assert_eq!(state.objects[&mine].damage_marked, 4);
    assert_eq!(state.objects[&p2_big].damage_marked, 3);
    assert!(!state.objects[&p1_creature].tapped && !state.objects[&p2_small].tapped);
}

/// CR 601.2c: an opponent with no creature has nothing to announce, so only P2 can
/// be the announcer and P0 isn't asked to pick one. "They control" is P2 whether
/// the target belongs to a spell (Evangelize) or an activated ability (Preacher).
#[test]
fn evangelize_and_preacher_take_a_creature_of_the_opponent_able_to_choose() {
    const EVANGELIZE: &str = "Buyback {2}{W}{W} (You may pay an additional {2}{W}{W} as you cast this spell. If you do, put this card into your hand as it resolves.)\nGain control of target creature of an opponent's choice they control.";
    const PREACHER: &str = "You may choose not to untap this creature during your untap step.\n{T}: For as long as this creature remains tapped, gain control of target creature of an opponent's choice they control.";
    for preacher in [false, true] {
        let mut s = GameScenario::new_n_player(3, 1);
        s.at_phase(Phase::PreCombatMain);
        let mine = s
            .add_creature_from_oracle(P0, "Preacher", 1, 1, PREACHER)
            .id();
        let theirs = [
            s.add_creature(P2, "P2 Bear", 2, 2).id(),
            s.add_creature(P2, "P2 Giant", 4, 4).id(),
        ];
        let spell = s
            .add_spell_to_hand_from_oracle(P0, "Evangelize", false, EVANGELIZE)
            .with_mana_cost(generic(0))
            .id();
        let mut runner = s.build();
        if preacher {
            act(
                &mut runner,
                GameAction::ActivateAbility {
                    source_id: mine,
                    ability_index: 0,
                    payment_mode: Default::default(),
                },
            );
        } else {
            cast(&mut runner, spell);
        }
        let mut slots = Vec::new();
        drive(&mut runner, |_, waiting| match waiting {
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost { index: 0 },
            _ => {
                let (player, legal) = target_prompt(waiting);
                slots.push((player, sorted(legal)));
                choose(TargetRef::Object(theirs[0]))
            }
        });
        assert_eq!(slots, vec![(P2, objects(&theirs))], "preacher: {preacher}");
        assert_eq!(runner.state().objects[&theirs[0]].controller, P0);
        assert_eq!(runner.state().objects[&theirs[1]].controller, P2);
    }
}

// ---------------------------------------------------------------------------
// Bladegriff Prototype
// ---------------------------------------------------------------------------

const BLADEGRIFF: &str = "Flying\nWhenever this creature deals combat damage to a player, destroy target nonland permanent of that player's choice that one of your opponents controls.";

/// CR 603.3d + CR 601.2c: the damaged player chooses the target among nonland
/// permanents controlled by an opponent of the ability's controller.
#[test]
fn bladegriff_prototype_damaged_player_picks_an_opponents_permanent() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let griff = s
        .add_creature_from_oracle(P0, "Bladegriff Prototype", 3, 2, BLADEGRIFF)
        .id();
    s.add_creature(P0, "P0 Bear", 2, 2);
    let p1_creature = s.add_creature(P1, "P1 Bear", 2, 2).id();
    s.add_basic_land(P1, engine::types::mana::ManaColor::Red);
    let p2_creature = s.add_creature(P2, "P2 Bear", 2, 2).id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(griff, AttackTarget::Player(P1))])
        .expect("attack");
    let mut prompts = 0;
    for _ in 0..40 {
        let waiting = runner.state().waiting_for.clone();
        match &waiting {
            WaitingFor::TriggerTargetSelection { .. } => {
                let (player, legal) = target_prompt(&waiting);
                prompts += 1;
                assert_eq!(player, P1, "the damaged player chooses");
                assert_eq!(sorted(legal), objects(&[p1_creature, p2_creature]));
                act(&mut runner, choose(TargetRef::Object(p2_creature)));
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            _ if prompts > 0 && runner.state().stack.is_empty() => break,
            _ => act(&mut runner, GameAction::PassPriority),
        }
    }
    assert_eq!(prompts, 1);
    assert_eq!(zone(&runner, p2_creature), Zone::Graveyard);
    assert_eq!(zone(&runner, p1_creature), Zone::Battlefield);
    assert_eq!(life(&runner, P1), 17);
}

// ---------------------------------------------------------------------------
// Disorienting Choice
// ---------------------------------------------------------------------------

const DISORIENTING_CHOICE: &str = "For each opponent, choose up to one target artifact or enchantment that player controls. For each permanent chosen this way, its controller may exile it. Then if one or more of the chosen permanents are still on the battlefield, you search your library for up to that many land cards, put them onto the battlefield tapped, then shuffle.";

/// P1 and P2 each control an artifact; each is chosen. `p1` and `p2` say whether
/// that player exiles theirs. Returns how many lands the search allows, if any.
fn disorienting_choice(p1: bool, p2: bool) -> Option<usize> {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    let own = s.add_artifact_from_oracle(P0, "P0 Relic", "").id();
    let relics = [
        s.add_artifact_from_oracle(P1, "P1 Relic", "").id(),
        s.add_artifact_from_oracle(P2, "P2 Relic", "").id(),
    ];
    let lands: Vec<ObjectId> = (0..3)
        .map(|i| s.add_land_to_library_top(P0, &format!("Land {i}")).id())
        .collect();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Disorienting Choice", false, DISORIENTING_CHOICE)
        .with_mana_cost(generic(0))
        .id();
    let mut runner = s.build();
    cast(&mut runner, spell);
    let mut deciders = Vec::new();
    let mut allowed = None;
    let mut slot = 0;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::TargetSelection { player, .. } => {
            assert_eq!(*player, P0);
            assert_eq!(target_prompt(waiting).1, objects(&[relics[slot]]));
            slot += 1;
            choose(TargetRef::Object(relics[slot - 1]))
        }
        WaitingFor::OptionalEffectChoice { player, .. } => {
            deciders.push(*player);
            GameAction::DecideOptionalEffect {
                accept: if *player == P1 { p1 } else { p2 },
            }
        }
        WaitingFor::SearchChoice {
            player,
            count,
            up_to,
            ..
        } => {
            assert_eq!(*player, P0);
            assert!(*up_to);
            allowed = Some(*count);
            GameAction::SelectCards {
                cards: lands[..*count].to_vec(),
            }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    assert_eq!(slot, 2, "one slot per opponent");
    assert_eq!(
        deciders,
        vec![P1, P2],
        "each controller decides in turn order"
    );
    assert_eq!(zone(&runner, own), Zone::Battlefield);
    for (relic, exiled) in relics.iter().zip([p1, p2]) {
        let expected = if exiled {
            Zone::Exile
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, *relic), expected);
    }
    let entered: Vec<_> = lands
        .iter()
        .filter(|id| zone(&runner, **id) == Zone::Battlefield)
        .collect();
    assert_eq!(entered.len(), allowed.unwrap_or(0));
    assert!(entered.iter().all(|id| runner.state().objects[id].tapped));
    allowed
}

#[test]
fn disorienting_choice_both_keep_theirs() {
    assert_eq!(disorienting_choice(false, false), Some(2));
}

#[test]
fn disorienting_choice_one_exiles() {
    assert_eq!(disorienting_choice(true, false), Some(1));
    assert_eq!(disorienting_choice(false, true), Some(1));
}

#[test]
fn disorienting_choice_both_exile_and_nothing_is_searched() {
    assert_eq!(disorienting_choice(true, true), None);
}

// ---------------------------------------------------------------------------
// Shellshock
// ---------------------------------------------------------------------------

const SHELLSHOCK: &str = "For each opponent, choose up to one target creature that player controls. Shellshock deals X damage to each of those creatures. You create a Mutagen token for each creature dealt damage this way. (They're artifacts with \"{1}, {T}, Sacrifice this token: Put a +1/+1 counter on target creature. Activate only as a sorcery.\")";

/// CR 115.1 + CR 608.2c: one target per opponent; X damage to each of them and
/// one Mutagen token per creature actually dealt damage.
fn shellshock(picks: [bool; 2]) -> (Vec<u32>, usize) {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature(P0, "P0 Wall", 0, 9);
    let walls = [
        s.add_creature(P1, "P1 Wall", 0, 9).id(),
        s.add_creature(P2, "P2 Wall", 0, 9).id(),
    ];
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Shellshock", true, SHELLSHOCK)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                engine::types::mana::ManaCostShard::X,
                engine::types::mana::ManaCostShard::Red,
            ],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, P0, ManaType::Red, 4);
    cast(&mut runner, spell);
    let mut slot = 0;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 3 },
        WaitingFor::TargetSelection { .. } => {
            assert_eq!(target_prompt(waiting).1, objects(&[walls[slot]]));
            slot += 1;
            GameAction::ChooseTarget {
                target: picks[slot - 1].then_some(TargetRef::Object(walls[slot - 1])),
            }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    assert_eq!(slot, 2, "one slot per opponent");
    let state = runner.state();
    let tokens = state
        .battlefield
        .iter()
        .filter(|id| {
            let o = &state.objects[id];
            o.is_token && o.controller == P0 && o.name == "Mutagen"
        })
        .count();
    (
        walls
            .iter()
            .map(|id| state.objects[id].damage_marked)
            .collect(),
        tokens,
    )
}

#[test]
fn shellshock_hits_one_creature_of_each_opponent() {
    assert_eq!(shellshock([true, true]), (vec![3, 3], 2));
}

#[test]
fn shellshock_may_skip_an_opponent() {
    assert_eq!(shellshock([false, true]), (vec![0, 3], 1));
}

// ---------------------------------------------------------------------------
// Ensnared by the Mara
// ---------------------------------------------------------------------------

const ENSNARED: &str = "Each opponent faces a villainous choice — They exile cards from the top of their library until they exile a nonland card, then you may cast that card without paying its mana cost, or that player exiles the top four cards of their library and Ensnared by the Mara deals damage equal to the total mana value of those exiled cards to that player.";

/// CR 701.55a + CR 701.55d: P1 takes the first option (P0 may cast the nonland
/// card P1 exiled) and P2 the second (their own top four, and the damage).
#[test]
fn ensnared_by_the_mara_acts_on_each_facing_players_library() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5"]);
    s.with_library_top(P1, &["B1", "B2"]);
    let p1_spell = s
        .add_creature_to_library_top(P1, "P1 Bear", 2, 2)
        .with_mana_cost(generic(2))
        .id();
    let p1_land = s.add_land_to_library_top(P1, "P1 Land").id();
    let p2_bottom = s
        .add_creature_to_library_top(P2, "P2 Fifth", 1, 1)
        .with_mana_cost(generic(9))
        .id();
    let p2_top: Vec<ObjectId> = [1, 2, 3, 0]
        .iter()
        .map(|mv| {
            s.add_creature_to_library_top(P2, "P2 Card", 1, 1)
                .with_mana_cost(generic(*mv))
                .id()
        })
        .collect();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Ensnared by the Mara", false, ENSNARED)
        .with_mana_cost(generic(0))
        .id();
    let mut runner = s.build();
    cast(&mut runner, spell);
    let mut faced = Vec::new();
    let mut offered = None;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::ChooseOneOfBranch { player, .. } => {
            faced.push(*player);
            GameAction::ChooseBranch {
                index: usize::from(*player == P2),
            }
        }
        WaitingFor::CastOffer { player, .. } => {
            offered = Some(*player);
            GameAction::FreeCastWindowChoice {
                selection: Some(p1_spell),
            }
        }
        WaitingFor::OptionalEffectChoice { player, .. } => {
            offered = Some(*player);
            GameAction::DecideOptionalEffect { accept: true }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    assert_eq!(faced, vec![P1, P2]);
    assert_eq!(
        offered,
        Some(P0),
        "the spell's controller may cast the card"
    );
    assert_eq!(zone(&runner, p1_land), Zone::Exile);
    assert_eq!(zone(&runner, p1_spell), Zone::Battlefield);
    assert_eq!(runner.state().objects[&p1_spell].controller, P0);
    assert!(p2_top.iter().all(|id| zone(&runner, *id) == Zone::Exile));
    assert_eq!(zone(&runner, p2_bottom), Zone::Library);
    assert_eq!(runner.state().players[0].library.len(), 5);
    assert_eq!(
        (life(&runner, P0), life(&runner, P1), life(&runner, P2)),
        (20, 20, 14)
    );
}

/// CR 608.2c: the iterated opponents each lose their own share; the opponent an
/// earlier instruction targeted doesn't lose everyone's.
#[test]
fn each_opponent_loses_life_after_an_earlier_targeted_opponent() {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    s.add_card_to_hand(P2, "P2 Card");
    let spell = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Two Instructions",
            false,
            "Target opponent discards a card. Each opponent loses 2 life.",
        )
        .with_mana_cost(generic(0))
        .id();
    let mut runner = s.build();
    runner.cast(spell).target_player(P2).resolve();
    settle(&mut runner);
    assert_eq!(runner.state().players[2].hand.len(), 0);
    assert_eq!(
        (life(&runner, P0), life(&runner, P1), life(&runner, P2)),
        (20, 18, 18)
    );
}

// ---------------------------------------------------------------------------
// Parnesse, the Subtle Brush
// ---------------------------------------------------------------------------

const PARNESSE: &str = "Whenever you or a permanent you control becomes the target of a spell or ability an opponent controls, counter that spell or ability unless that player pays 4 life.\nWhenever you copy a spell, up to one target opponent may also copy that spell. They may choose new targets for that copy.";
const SHOCK: &str = "Shock deals 2 damage to any target.";
const FORK: &str = "Copy target instant or sorcery spell. You may choose new targets for the copy.";

/// P0 copies their own Shock aimed at P1 and Parnesse triggers. P0 targets
/// `target`, who copies it too when `accepts` and points that copy at P1's wall.
/// Returns (who was asked to copy, who retargeted, P1's life, damage on the wall).
fn parnesse(
    target: Option<PlayerId>,
    accepts: bool,
) -> (Vec<PlayerId>, Vec<PlayerId>, i32, u32) {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Parnesse, the Subtle Brush", 4, 4, PARNESSE);
    let wall = s.add_creature(P1, "P1 Wall", 0, 9).id();
    let shock = s
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(generic(0))
        .id();
    let fork = s
        .add_spell_to_hand_from_oracle(P0, "Fork", true, FORK)
        .with_mana_cost(generic(0))
        .id();
    let mut runner = s.build();
    cast(&mut runner, shock);
    let slot = runner.state().waiting_for.clone();
    assert_eq!(target_prompt(&slot).0, P0);
    act(&mut runner, choose(TargetRef::Player(P1)));
    cast(&mut runner, fork);
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        act(&mut runner, choose(TargetRef::Object(shock)));
    }
    let mut may = Vec::new();
    let mut retargets = Vec::new();
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::TriggerTargetSelection { player, .. } => {
            assert_eq!(*player, P0);
            assert_eq!(
                sorted(target_prompt(waiting).1),
                vec![TargetRef::Player(P1), TargetRef::Player(P2)]
            );
            GameAction::ChooseTarget {
                target: target.map(TargetRef::Player),
            }
        }
        WaitingFor::OptionalEffectChoice { player, .. } => {
            may.push(*player);
            GameAction::DecideOptionalEffect { accept: accepts }
        }
        WaitingFor::CopyRetarget { player, .. } => {
            retargets.push(*player);
            if *player == P0 {
                GameAction::KeepAllCopyTargets
            } else {
                choose(TargetRef::Object(wall))
            }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    (
        may,
        retargets,
        life(&runner, P1),
        runner.state().objects[&wall].damage_marked,
    )
}

/// CR 707.10 + CR 707.10c: the targeted opponent decides, controls the copy they
/// make and chooses its new targets.
#[test]
fn parnesse_targeted_opponent_copies_and_retargets() {
    assert_eq!(parnesse(Some(P2), true), (vec![P2], vec![P0, P2], 16, 2));
}

/// CR 608.2d + CR 115.6: the opponent may decline, and P0 may target nobody; in
/// both cases only the original and P0's copy resolve.
#[test]
fn parnesse_no_copy_when_declined_or_untargeted() {
    assert_eq!(parnesse(Some(P2), false), (vec![P2], vec![P0], 16, 0));
    assert_eq!(parnesse(None, true), (vec![], vec![P0], 16, 0));
}

// ---------------------------------------------------------------------------
// The Black Gate
// ---------------------------------------------------------------------------

const BLACK_GATE: &str = "As The Black Gate enters, you may pay 3 life. If you don't, it enters tapped.\n{T}: Add {B}.\n{1}{B}, {T}: Choose a player with the most life or tied for most life. Target creature can't be blocked by creatures that player controls this turn.";

/// CR 608.2d: the player is chosen on resolution among those with the most life;
/// only that player's creatures can't block the target.
#[test]
fn the_black_gate_stops_only_the_chosen_players_blockers() {
    for (chosen, blocks) in [(P1, false), (P2, true)] {
        let mut s = GameScenario::new_n_player(3, 1);
        s.at_phase(Phase::PreCombatMain);
        s.with_life(P0, 10);
        let gate = s
            .add_land_from_oracle(P0, "The Black Gate", BLACK_GATE)
            .id();
        let attacker = s.add_creature(P0, "P0 Bear", 2, 2).id();
        let blocker = s.add_creature(P1, "P1 Bear", 2, 2).id();
        let mut runner = s.build();
        give_mana(&mut runner, P0, ManaType::Black, 2);
        let index = runner.state().objects[&gate]
            .abilities
            .iter()
            .position(|a| a.effect.target_filter().is_some() || a.sub_ability.is_some())
            .expect("the activated ability");
        act(
            &mut runner,
            GameAction::ActivateAbility {
                source_id: gate,
                ability_index: index,
                payment_mode: Default::default(),
            },
        );
        let mut asked = false;
        drive(&mut runner, |_, waiting| match waiting {
            WaitingFor::TargetSelection { .. } => {
                assert_eq!(target_prompt(waiting).1, objects(&[attacker, blocker]));
                choose(TargetRef::Object(attacker))
            }
            WaitingFor::NamedChoice {
                player, options, ..
            } => {
                asked = true;
                assert_eq!(*player, P0);
                assert_eq!(options.len(), 2, "P0 has less life: {options:?}");
                GameAction::ChooseOption {
                    choice: options[usize::from(chosen == P2)].clone(),
                }
            }
            other => panic!("unexpected prompt {other:?}"),
        });
        assert!(asked);
        runner.advance_to_combat();
        runner
            .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
            .expect("attack");
        while matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && runner.state().phase == Phase::DeclareAttackers
        {
            act(&mut runner, GameAction::PassPriority);
        }
        let blocked = matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) && runner.declare_blockers(&[(blocker, attacker)]).is_ok();
        assert_eq!(blocked, blocks, "chosen {chosen:?}");
    }
}

// ---------------------------------------------------------------------------
// Genesis of the Daleks
// ---------------------------------------------------------------------------

const GENESIS: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI, II, III — Create a 3/3 black Dalek artifact creature token with menace for each lore counter on Genesis of the Daleks.\nIV — Target opponent faces a villainous choice — Destroy all Dalek creatures and each of your opponents loses life equal to the total power of Daleks that died this turn, or destroy all non-Dalek creatures.";

/// CR 714.2b + CR 701.55a: P0's Saga reaches chapter IV and P0 targets P2, who
/// chooses. Returns (Daleks left, other creatures left, life of P0/P1/P2).
fn genesis_of_the_daleks(branch: usize) -> (usize, usize, [i32; 3]) {
    let mut s = GameScenario::new_n_player(3, 1);
    s.at_phase(Phase::Draw);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    let saga = s
        .add_creature(P0, "Genesis of the Daleks", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(GENESIS)
        .id();
    s.with_counter(saga, engine::types::counter::CounterType::Lore, 3);
    let daleks: Vec<ObjectId> = (0..2)
        .map(|_| {
            s.add_creature(P0, "Dalek", 3, 3)
                .with_subtypes(vec!["Dalek"])
                .id()
        })
        .collect();
    let bears = [
        s.add_creature(P1, "P1 Bear", 2, 2).id(),
        s.add_creature(P2, "P2 Bear", 2, 2).id(),
    ];
    let mut runner = s.build();
    runner.advance_to_phase(Phase::PreCombatMain);
    let mut faced = Vec::new();
    let mut targeted = 0;
    drive(&mut runner, |_, waiting| match waiting {
        WaitingFor::TriggerTargetSelection { player, .. } => {
            targeted += 1;
            assert_eq!(*player, P0);
            assert_eq!(
                sorted(target_prompt(waiting).1),
                vec![TargetRef::Player(P1), TargetRef::Player(P2)]
            );
            choose(TargetRef::Player(P2))
        }
        WaitingFor::ChooseOneOfBranch { player, .. } => {
            faced.push(*player);
            GameAction::ChooseBranch { index: branch }
        }
        other => panic!("unexpected prompt {other:?}"),
    });
    assert_eq!((targeted, faced), (1, vec![P2]));
    let left = |ids: &[ObjectId]| {
        ids.iter()
            .filter(|id| zone(&runner, **id) == Zone::Battlefield)
            .count()
    };
    (
        left(&daleks),
        left(&bears),
        [life(&runner, P0), life(&runner, P1), life(&runner, P2)],
    )
}

/// CR 608.2c: the two 3/3 Daleks die, so each of P0's opponents loses 6.
#[test]
fn genesis_of_the_daleks_targeted_opponent_destroys_the_daleks() {
    assert_eq!(genesis_of_the_daleks(0), (0, 2, [20, 14, 14]));
}

#[test]
fn genesis_of_the_daleks_targeted_opponent_destroys_the_rest() {
    assert_eq!(genesis_of_the_daleks(1), (2, 0, [20, 20, 20]));
}
