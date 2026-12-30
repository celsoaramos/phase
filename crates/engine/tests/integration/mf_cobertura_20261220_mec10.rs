//! Cartas da fila de cobertura do motor (rodada mec10 de 20/12/2026).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::AbilityCost;
use engine::types::ability::TargetRef;
use engine::types::actions::{GameAction, UnlessCostBranch};
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::{PlayerCounterKind, PlayerId};
use engine::types::zones::Zone;

// ---------------------------------------------------------------- Minthara, Merciless Soul

const MINTHARA: &str = "Minthara has ward {X}, where X is the number of experience counters you have.\nAt the beginning of your end step, if a permanent you controlled left the battlefield this turn, you get an experience counter.\nCreatures you control get +1/+0 for each experience counter you have.";

const SHOCK: &str = "Shock deals 2 damage to any target.";

/// P1 controls Minthara with `experience` counters; P0 holds a free Shock and
/// `mana` colorless mana in pool.
fn minthara_board(experience: u32, mana: usize) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let minthara = sc
        .add_creature(P1, "Minthara, Merciless Soul", 2, 2)
        .from_oracle_text(MINTHARA)
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_mana_pool(
        P0,
        (0..mana)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    runner.state_mut().players[1].add_player_counters(&PlayerCounterKind::Experience, experience);
    (runner, minthara, shock)
}

/// Passes priority until ward asks its "unless pays" question and returns
/// the asked cost, or `None` if the stack empties without asking.
fn ward_prompt(runner: &mut GameRunner) -> Option<AbilityCost> {
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::UnlessPayment { cost, .. } => return Some(cost),
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return None,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    None
}

fn generic(n: u32) -> AbilityCost {
    AbilityCost::Mana {
        cost: ManaCost::generic(n),
    }
}

/// CR 702.21a: Minthara's ward costs {X}, X = its controller's experience
/// counters. Declining counters the Shock.
#[test]
fn minthara_ward_asks_one_mana_per_experience_counter() {
    let (mut runner, minthara, shock) = minthara_board(3, 0);
    runner.cast(shock).target_object(minthara).commit();
    assert_eq!(ward_prompt(&mut runner), Some(generic(3)));
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("decline ward");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&shock].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&minthara].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&minthara].damage_marked, 0);
}

/// Control: paying the {X} lets the Shock resolve and kill Minthara.
#[test]
fn minthara_ward_paid_lets_the_spell_resolve() {
    let (mut runner, minthara, shock) = minthara_board(2, 2);
    runner.cast(shock).target_object(minthara).commit();
    assert_eq!(ward_prompt(&mut runner), Some(generic(2)));
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("pay ward");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&minthara].zone, Zone::Graveyard);
}

/// CR 702.21b: the X of a variable ward cost is read as the ward ability
/// resolves, not when it triggers.
#[test]
fn minthara_ward_reads_experience_when_it_resolves() {
    let (mut runner, minthara, shock) = minthara_board(1, 0);
    runner.cast(shock).target_object(minthara).commit();
    runner.state_mut().players[1].add_player_counters(&PlayerCounterKind::Experience, 3);
    assert_eq!(ward_prompt(&mut runner), Some(generic(4)));
}

// ---------------------------------------------------------------- Lim-Dûl's Hex

const LIM_DULS_HEX: &str = "At the beginning of your upkeep, for each player, this enchantment deals 1 damage to that player unless they pay {B} or {3}.";

/// P0 controls the Hex; P1 has a Swamp to pay {B}. Both have library cards.
fn hex_board() -> GameRunner {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Untap);
    sc.add_enchantment_from_oracle(P0, "Lim-Dûl's Hex", LIM_DULS_HEX);
    sc.add_basic_land(P1, ManaColor::Black);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.advance_until_stack_empty();
    runner
}

fn unless_prompt(runner: &GameRunner) -> (PlayerId, usize) {
    match &runner.state().waiting_for {
        WaitingFor::UnlessPaymentChooseCost { player, costs, .. } => (*player, costs.len()),
        WaitingFor::UnlessPayment { player, .. } => (*player, 1),
        other => panic!("expected an unless prompt, got {other:?}"),
    }
}

/// CR 608.2c + CR 118.12a: "for each player, … that player unless they pay"
/// asks every player in turn (APNAP), each paying for themselves.
#[test]
fn lim_duls_hex_asks_each_player_for_themselves() {
    let mut runner = hex_board();
    assert_eq!(
        unless_prompt(&runner),
        (P0, 2),
        "the active player answers first, {{B}} or {{3}}"
    );
    runner
        .act(GameAction::ChooseUnlessCostBranch {
            choice: UnlessCostBranch::Decline,
        })
        .expect("P0 declines");
    assert_eq!(
        unless_prompt(&runner).0,
        P1,
        "then the other player answers"
    );
    runner
        .act(GameAction::ChooseUnlessCostBranch {
            choice: UnlessCostBranch::Pay { index: 0 },
        })
        .expect("P1 pays {B}");
    finish_payment(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(runner.life(P0), 19, "P0 declined and took 1");
    assert_eq!(runner.life(P1), 20, "P1 paid {{B}} and took nothing");
}

/// Control: nobody pays, so every player takes 1.
#[test]
fn lim_duls_hex_hits_every_player_who_declines() {
    let mut runner = hex_board();
    for _ in 0..2 {
        runner
            .act(GameAction::ChooseUnlessCostBranch {
                choice: UnlessCostBranch::Decline,
            })
            .expect("decline");
    }
    runner.advance_until_stack_empty();
    assert_eq!(runner.life(P0), 19);
    assert_eq!(runner.life(P1), 19);
}

/// Completes a chosen mana branch of an unless prompt.
fn finish_payment(runner: &mut GameRunner) {
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::UnlessPayment { .. } => {
                runner
                    .act(GameAction::PayUnlessCost { pay: true })
                    .expect("pay the chosen branch");
            }
            _ => return,
        }
    }
}

// ---------------------------------------------------------------- Auntie Ool, Cursewretch

const AUNTIE_OOL: &str = "Ward—Blight 2. (To blight 2, a player puts two -1/-1 counters on a creature they control.)\nWhenever one or more -1/-1 counters are put on a creature, draw a card if you control that creature. If you don't control it, its controller loses 1 life.";

/// P0 controls Auntie Ool; P1 controls a 3/3 and casts a free Shock at her.
fn auntie_board() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let auntie = sc
        .add_creature(P0, "Auntie Ool, Cursewretch", 4, 4)
        .as_legendary()
        .from_oracle_text_with_keywords(&["Ward"], AUNTIE_OOL)
        .id();
    let ogre = sc.add_creature(P1, "Hill Ogre", 3, 3).id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P1, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let mut runner = sc.build();
    runner
        .act(GameAction::PassPriority)
        .expect("P0 passes to P1");
    runner.cast(shock).target_object(auntie).commit();
    (runner, auntie, ogre, shock)
}

/// CR 702.21a + CR 701.68a: ward—blight 2 asks the Shock's controller to put
/// two -1/-1 counters on a creature they control; paying lets the Shock
/// resolve, and Auntie's own trigger costs that player 1 life.
#[test]
fn auntie_ool_ward_is_paid_by_blighting_a_creature() {
    let (mut runner, auntie, ogre, shock) = auntie_board();
    assert!(
        matches!(ward_prompt(&mut runner), Some(AbilityCost::Blight { .. })),
        "ward asks for blight 2"
    );
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("choose to blight");
    runner
        .act(GameAction::SelectCards { cards: vec![ogre] })
        .expect("blight the ogre");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&ogre]
            .counters
            .get(&engine::types::counter::CounterType::Minus1Minus1)
            .copied()
            .unwrap_or(0),
        2
    );
    assert_eq!(
        runner.state().objects[&auntie].damage_marked,
        2,
        "Shock resolved"
    );
    assert_eq!(runner.state().objects[&shock].zone, Zone::Graveyard);
    assert_eq!(
        runner.life(P1),
        19,
        "Auntie's trigger: the ogre's controller loses 1"
    );
}

/// Control: declining the blight counters the Shock.
#[test]
fn auntie_ool_ward_counters_when_declined() {
    let (mut runner, auntie, ogre, _shock) = auntie_board();
    assert!(ward_prompt(&mut runner).is_some());
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("decline");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&auntie].damage_marked,
        0,
        "Shock was countered"
    );
    assert_eq!(
        runner.state().objects[&ogre]
            .counters
            .get(&engine::types::counter::CounterType::Minus1Minus1)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(runner.life(P1), 20);
}

// ---------------------------------------------------------------- Banefire / Demonfire

const BANEFIRE: &str = "Banefire deals X damage to any target.\nIf X is 5 or more, this spell can't be countered and the damage can't be prevented.";

const DEMONFIRE: &str = "Demonfire deals X damage to any target. If a creature dealt damage this way would die this turn, exile it instead.\nHellbent — If you have no cards in hand, this spell can't be countered and the damage can't be prevented.";

const SHIELD_WALL: &str = "Prevent all damage that would be dealt to this creature.";

const COUNTER: &str = "Counter target spell.";

fn x_red_cost() -> ManaCost {
    ManaCost::Cost {
        shards: vec![ManaCostShard::X, ManaCostShard::Red],
        generic: 0,
    }
}

/// P0 holds the X spell (`name`, `oracle`) with one red and eight colorless
/// mana; P1 controls a 0/10 that prevents all damage dealt to it and holds a
/// free "Counter target spell."
fn x_burn_board(name: &str, oracle: &str) -> (GameScenario, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, name, false, oracle)
        .with_mana_cost(x_red_cost())
        .id();
    let wall = sc
        .add_creature_from_oracle(P1, "Shield Wall", 0, 10, SHIELD_WALL)
        .id();
    let counter = sc
        .add_spell_to_hand_from_oracle(P1, "Counter Thing", true, COUNTER)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut pool = vec![ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![])];
    pool.extend((0..8).map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![])));
    sc.with_mana_pool(P0, pool);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    (sc, spell, wall, counter)
}

/// Casts `spell` for its owner, answering X and the target, until it waits on
/// the stack with priority.
fn cast_with(runner: &mut GameRunner, spell: ObjectId, x: Option<u32>, target: TargetRef) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast the spell");
    let mut target = Some(target);
    for _ in 0..16 {
        let action = match &runner.state().waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX {
                value: x.expect("an X spell"),
            },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: target.take(),
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } => return,
            other => panic!("unexpected cast prompt: {other:?}"),
        };
        runner.act(action).expect("answer the cast prompt");
    }
    panic!("the cast did not finish");
}

fn damage_on(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

/// CR 615.12: with X of 5 or more Banefire's damage can't be prevented, so the
/// wall's prevention shield prevents none of it.
#[test]
fn banefire_with_x_five_deals_unpreventable_damage() {
    let (sc, banefire, wall, _) = x_burn_board("Banefire", BANEFIRE);
    let mut runner = sc.build();
    cast_with(&mut runner, banefire, Some(5), TargetRef::Object(wall));
    runner.advance_until_stack_empty();
    assert_eq!(damage_on(&runner, wall), 5);
}

/// Control: with X of 4 the wall prevents all of it.
#[test]
fn banefire_with_x_four_is_prevented() {
    let (sc, banefire, wall, _) = x_burn_board("Banefire", BANEFIRE);
    let mut runner = sc.build();
    cast_with(&mut runner, banefire, Some(4), TargetRef::Object(wall));
    runner.advance_until_stack_empty();
    assert_eq!(damage_on(&runner, wall), 0);
}

/// P0 casts the X spell at P1, then P1 answers with its free counterspell.
fn burn_into_counter(name: &str, oracle: &str, x: u32) -> GameRunner {
    let (sc, spell, _, counter) = x_burn_board(name, oracle);
    let mut runner = sc.build();
    cast_with(&mut runner, spell, Some(x), TargetRef::Player(P1));
    runner.act(GameAction::PassPriority).expect("P0 passes");
    cast_with(&mut runner, counter, None, TargetRef::Object(spell));
    runner.advance_until_stack_empty();
    runner
}

/// CR 101.2: with X of 5 or more Banefire can't be countered and still
/// deals its damage.
#[test]
fn banefire_with_x_five_cant_be_countered() {
    let runner = burn_into_counter("Banefire", BANEFIRE, 5);
    assert_eq!(runner.life(P1), 15);
}

/// Control: with X of 4 the counterspell counters it.
#[test]
fn banefire_with_x_four_is_countered() {
    let runner = burn_into_counter("Banefire", BANEFIRE, 4);
    assert_eq!(runner.life(P1), 20);
}

/// Hellbent: Demonfire was P0's last card, so as it resolves P0's hand is
/// empty, the spell can't be countered and its damage can't be prevented.
#[test]
fn demonfire_hellbent_damage_cant_be_prevented() {
    let (sc, demonfire, wall, _) = x_burn_board("Demonfire", DEMONFIRE);
    let mut runner = sc.build();
    cast_with(&mut runner, demonfire, Some(3), TargetRef::Object(wall));
    runner.advance_until_stack_empty();
    assert_eq!(damage_on(&runner, wall), 3);
}

/// Control: a second card in P0's hand turns hellbent off, so the wall
/// prevents the damage.
#[test]
fn demonfire_with_a_card_in_hand_is_prevented() {
    let (mut sc, demonfire, wall, _) = x_burn_board("Demonfire", DEMONFIRE);
    sc.add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK);
    let mut runner = sc.build();
    cast_with(&mut runner, demonfire, Some(3), TargetRef::Object(wall));
    runner.advance_until_stack_empty();
    assert_eq!(damage_on(&runner, wall), 0);
}

/// Hellbent also keeps Demonfire from being countered.
#[test]
fn demonfire_hellbent_cant_be_countered() {
    let runner = burn_into_counter("Demonfire", DEMONFIRE, 3);
    assert_eq!(runner.life(P1), 17);
}
