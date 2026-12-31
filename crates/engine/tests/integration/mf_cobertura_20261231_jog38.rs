//! Cobertura 31/12, faixa A (jogadores e escolhas), bloco 38: cartas da fila
//! jogadas pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn settle(runner: &mut GameRunner) {
    for _ in 0..80 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

fn fund(runner: &mut GameRunner, kinds: &[ManaType]) {
    for kind in kinds {
        let _ = runner
            .state_mut()
            .add_mana_to_pool(P0, ManaUnit::new(*kind, ObjectId(0), false, vec![]));
    }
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

fn hand_size(runner: &GameRunner) -> usize {
    runner.state().players[0].hand.len()
}

fn life(runner: &GameRunner) -> i32 {
    runner.state().players[0].life
}

/// Pass priority, declining combat, until P0's precombat main of a later turn.
fn advance_to_next_p0_main(runner: &mut GameRunner) {
    let after_turn = runner.state().turn_number;
    for _ in 0..400 {
        let state = runner.state();
        if state.active_player == P0
            && state.phase == Phase::PreCombatMain
            && state.turn_number > after_turn
            && state.stack.is_empty()
            && matches!(&state.waiting_for, WaitingFor::Priority { player } if *player == P0)
        {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            other => panic!("unexpected prompt while advancing turns: {other:?}"),
        };
        act(runner, action);
    }
    panic!("never reached P0's next main phase");
}

// ---------------------------------------------------------------------------
// Sigarda's Splendor: a life total noted for the enchantment (CR 607.2e)
// ---------------------------------------------------------------------------

const SIGARDA: &str = "As this enchantment enters, note your life total.\nAt the beginning of your upkeep, draw a card if your life total is greater than or equal to the last noted life total for this enchantment. Then note your life total.\nWhenever you cast a white spell, you gain 1 life.";

struct SigardaTable {
    runner: GameRunner,
    splendor: ObjectId,
    prayer: ObjectId,
    shock: ObjectId,
}

/// P0 (20 life) holds Sigarda's Splendor, a white "{W}: Draw a card." sorcery
/// and a red one; both libraries are stocked.
fn sigarda_table() -> SigardaTable {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let splendor = sc
        .add_enchantment_to_hand_from_oracle(P0, "Sigarda's Splendor", SIGARDA)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::White],
            generic: 2,
        })
        .id();
    let prayer = sc
        .add_spell_to_hand_from_oracle(P0, "Quiet Prayer", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 0,
        })
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Loud Prayer", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_library_top(P0, &["Plains"; 20]);
    sc.with_library_top(P1, &["Mountain"; 20]);
    let mut runner = sc.build();
    fund(
        &mut runner,
        &[
            ManaType::White,
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    cast(&mut runner, splendor);
    settle(&mut runner);
    assert_eq!(runner.state().objects[&splendor].zone, Zone::Battlefield);
    SigardaTable {
        runner,
        splendor,
        prayer,
        shock,
    }
}

/// The upkeep draw compares the current life total with the one noted for the
/// enchantment: 17 against the 20 noted as it entered draws nothing, and the
/// upkeep notes 17 anyway; 19 against that 17 draws a card.
#[test]
fn sigardas_splendor_draws_only_at_or_above_the_last_noted_life_total() {
    let SigardaTable { mut runner, .. } = sigarda_table();

    runner.state_mut().players[0].life = 17;
    let before = hand_size(&runner);
    advance_to_next_p0_main(&mut runner);
    assert_eq!(
        hand_size(&runner),
        before + 1,
        "17 is below the 20 noted as it entered: only the draw step's card"
    );

    runner.state_mut().players[0].life = 19;
    let before = hand_size(&runner);
    advance_to_next_p0_main(&mut runner);
    assert_eq!(
        hand_size(&runner),
        before + 2,
        "19 is at least the 17 the last upkeep noted: the draw step and the trigger"
    );
}

/// Control: an unchanged life total is "greater than or equal to" the note, so
/// every upkeep draws; the note is the enchantment's, not the player's.
#[test]
fn sigardas_splendor_draws_with_an_unchanged_life_total() {
    let SigardaTable {
        mut runner,
        splendor,
        ..
    } = sigarda_table();
    let before = hand_size(&runner);
    advance_to_next_p0_main(&mut runner);
    assert_eq!(hand_size(&runner), before + 2);
    assert_eq!(life(&runner), 20);
    assert_eq!(
        runner.state().players[0].noted_number,
        None,
        "the life total is noted for the enchantment, not for its controller"
    );
    assert!(runner.state().objects[&splendor]
        .noted_values
        .iter()
        .all(|noted| noted.value == 20));
}

/// A new object has no notes (CR 400.7): returned to the battlefield, the
/// enchantment notes the life total again as it enters, and the upkeep reads
/// that note rather than the one made before it left.
#[test]
fn sigardas_splendor_returned_reads_only_its_new_note() {
    let SigardaTable {
        mut runner,
        splendor,
        ..
    } = sigarda_table();
    runner.state_mut().players[0].life = 12;
    engine::game::zones::move_to_zone(runner.state_mut(), splendor, Zone::Hand, &mut Vec::new());
    assert!(runner.state().objects[&splendor].noted_values.is_empty());
    fund(
        &mut runner,
        &[
            ManaType::White,
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    cast(&mut runner, splendor);
    settle(&mut runner);
    runner.state_mut().players[0].life = 13;
    let before = hand_size(&runner);
    advance_to_next_p0_main(&mut runner);
    assert_eq!(
        hand_size(&runner),
        before + 2,
        "13 is at least the 12 noted as it re-entered (not the 20 noted before)"
    );
}

/// "Whenever you cast a white spell, you gain 1 life": the white sorcery gains
/// a life, the red one does not.
#[test]
fn sigardas_splendor_gains_life_only_for_white_spells() {
    let SigardaTable {
        mut runner,
        prayer,
        shock,
        ..
    } = sigarda_table();
    fund(&mut runner, &[ManaType::White]);
    cast(&mut runner, prayer);
    settle(&mut runner);
    assert_eq!(life(&runner), 21);
    fund(&mut runner, &[ManaType::Red]);
    cast(&mut runner, shock);
    settle(&mut runner);
    assert_eq!(life(&runner), 21);
}

// ---------------------------------------------------------------------------
// Spry and Mighty: an exact choice and the spread of the chosen powers
// ---------------------------------------------------------------------------

const SPRY: &str = "Choose exactly two creatures you control. You draw X cards and the chosen creatures get +X/+X and gain trample until end of turn, where X is the difference between the chosen creatures' powers.";

const P2: engine::types::player::PlayerId = engine::types::player::PlayerId(2);

struct SpryTable {
    runner: GameRunner,
    spry: ObjectId,
    own: Vec<ObjectId>,
    rivals: Vec<ObjectId>,
}

/// A three-player table: P0 controls `own` creatures and holds Spry and Mighty
/// ({4}{G}); P1 and P2 each control a bigger creature.
fn spry_table(own: &[(&str, i32, i32)]) -> SpryTable {
    let mut sc = GameScenario::new_n_player(3, 38);
    sc.at_phase(Phase::PreCombatMain);
    let own = own
        .iter()
        .map(|(name, power, toughness)| sc.add_creature(P0, name, *power, *toughness).id())
        .collect();
    let rivals = vec![
        sc.add_creature(P1, "Rival Giant", 7, 7).id(),
        sc.add_creature(P2, "Distant Wurm", 6, 6).id(),
    ];
    let spry = sc
        .add_spell_to_hand_from_oracle(P0, "Spry and Mighty", false, SPRY)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 4,
        })
        .id();
    sc.with_library_top(P0, &["Forest"; 20]);
    sc.with_library_top(P1, &["Island"; 20]);
    sc.with_library_top(P2, &["Swamp"; 20]);
    let mut runner = sc.build();
    fund(
        &mut runner,
        &[
            ManaType::Green,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    SpryTable {
        runner,
        spry,
        own,
        rivals,
    }
}

/// Casts Spry and Mighty and picks `pick` when the choice is offered. Returns
/// the objects offered and the bounds of the choice, if one was offered.
fn resolve_spry(
    table: &mut SpryTable,
    pick: &[ObjectId],
) -> Option<(Vec<ObjectId>, u32, Option<u32>)> {
    use engine::types::ability::TargetRef;

    let runner = &mut table.runner;
    cast(runner, table.spry);
    let mut offered = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return offered,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            WaitingFor::ChooseObjectsSelection {
                player,
                eligible,
                min,
                max,
                ..
            } => {
                assert_eq!(player, P0, "the caster chooses");
                let ids = eligible
                    .iter()
                    .filter_map(|choice| match choice {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                offered = Some((ids, min, max));
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: pick.iter().map(|id| TargetRef::Object(*id)).collect(),
                    },
                );
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the stack never emptied");
}

fn pt(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let obj = &runner.state().objects[&id];
    (obj.power, obj.toughness)
}

fn tramples(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].has_keyword(&engine::types::keywords::Keyword::Trample)
}

/// CR 608.2d + CR 115.1: the two creatures are chosen as the spell resolves,
/// among P0's creatures only, and are not targets. X is the larger chosen
/// power minus the smaller: 5 - 2 = 3 cards, +3/+3 and trample on both chosen
/// creatures until end of turn (CR 611.2a, CR 514.2); the unchosen creature
/// and the opponents' creatures are untouched.
#[test]
fn spry_and_mighty_draws_the_power_spread_and_pumps_the_chosen_pair() {
    let mut table = spry_table(&[("Bear", 2, 2), ("Ogre", 5, 3), ("Elf", 1, 1)]);
    let (bear, ogre, elf) = (table.own[0], table.own[1], table.own[2]);
    let hand_before = hand_size(&table.runner);
    let (offered, min, max) =
        resolve_spry(&mut table, &[bear, ogre]).expect("the creatures are chosen on resolution");
    let mut offered = offered;
    offered.sort();
    let mut own = table.own.clone();
    own.sort();
    assert_eq!(offered, own, "only P0's creatures can be chosen");
    assert_eq!((min, max), (2, Some(2)), "exactly two");

    let runner = &table.runner;
    assert_eq!(
        hand_size(runner),
        hand_before - 1 + 3,
        "X = 5 - 2 = 3 cards"
    );
    assert_eq!(pt(runner, bear), (Some(5), Some(5)));
    assert_eq!(pt(runner, ogre), (Some(8), Some(6)));
    assert!(tramples(runner, bear) && tramples(runner, ogre));
    assert_eq!(pt(runner, elf), (Some(1), Some(1)), "the unchosen creature");
    assert!(!tramples(runner, elf));
    for rival in table.rivals.clone() {
        assert!(!tramples(&table.runner, rival));
    }
    assert_eq!(pt(&table.runner, table.rivals[0]), (Some(7), Some(7)));

    advance_to_next_p0_main(&mut table.runner);
    assert_eq!(
        pt(&table.runner, bear),
        (Some(2), Some(2)),
        "until end of turn"
    );
    assert!(!tramples(&table.runner, ogre));
}

/// Control: the other pair. 2 - 1 = 1 card and +1/+1; the Ogre stays a 5/3.
#[test]
fn spry_and_mighty_reads_the_pair_actually_chosen() {
    let mut table = spry_table(&[("Bear", 2, 2), ("Ogre", 5, 3), ("Elf", 1, 1)]);
    let (bear, ogre, elf) = (table.own[0], table.own[1], table.own[2]);
    let hand_before = hand_size(&table.runner);
    resolve_spry(&mut table, &[elf, bear]).expect("the creatures are chosen on resolution");
    let runner = &table.runner;
    assert_eq!(hand_size(runner), hand_before - 1 + 1, "X = 2 - 1 = 1 card");
    assert_eq!(pt(runner, bear), (Some(3), Some(3)));
    assert_eq!(pt(runner, elf), (Some(2), Some(2)));
    assert!(tramples(runner, bear) && tramples(runner, elf));
    assert_eq!(pt(runner, ogre), (Some(5), Some(3)));
    assert!(!tramples(runner, ogre));
}

/// Equal powers: the difference is 0, so nothing is drawn and the pump adds
/// nothing, but the chosen creatures still gain trample.
#[test]
fn spry_and_mighty_with_equal_powers_only_grants_trample() {
    let mut table = spry_table(&[("Bear", 2, 2), ("Wolf", 2, 4)]);
    let (bear, wolf) = (table.own[0], table.own[1]);
    let hand_before = hand_size(&table.runner);
    resolve_spry(&mut table, &[bear, wolf]);
    let runner = &table.runner;
    assert_eq!(hand_size(runner), hand_before - 1, "X = 0");
    assert_eq!(pt(runner, bear), (Some(2), Some(2)));
    assert_eq!(pt(runner, wolf), (Some(2), Some(4)));
    assert!(tramples(runner, bear) && tramples(runner, wolf));
}

/// Ruling: if you don't control two creatures as Spry and Mighty resolves, the
/// spell won't do anything — the lone creature gains nothing and no card is
/// drawn.
#[test]
fn spry_and_mighty_with_one_creature_does_nothing() {
    let mut table = spry_table(&[("Ogre", 5, 3)]);
    let ogre = table.own[0];
    let hand_before = hand_size(&table.runner);
    resolve_spry(&mut table, &[ogre]);
    let runner = &table.runner;
    assert_eq!(hand_size(runner), hand_before - 1, "no card is drawn");
    assert_eq!(pt(runner, ogre), (Some(5), Some(3)));
    assert!(!tramples(runner, ogre));
    assert_eq!(
        runner.state().objects[&table.spry].zone,
        Zone::Graveyard,
        "the spell still resolves"
    );
}

// ---------------------------------------------------------------------------
// The Keepers: a target opponent compared with you as you activate the ability
// ---------------------------------------------------------------------------

const KEEPER_LIGHT: &str = "{W}, {T}: Choose target opponent who has more life than you do as you activate this ability. You gain 3 life.";
const KEEPER_FLAME: &str = "{R}, {T}: Choose target opponent who has more life than you do as you activate this ability. This creature deals 2 damage to that player.";
const KEEPER_MIND: &str = "{U}, {T}: Choose target opponent who has at least two more cards in hand than you do as you activate this ability. Draw a card.";
const KEEPER_BEASTS: &str = "{G}, {T}: Choose target opponent who controls more creatures than you do as you activate this ability. Create a 2/2 green Beast creature token.";
const KEEPER_DEAD: &str = "{B}, {T}: Choose target opponent who has at least two fewer creature cards in their graveyard than you do as you activate this ability. Destroy target nonblack creature that player controls.";

/// A three-player table with P0's Keeper on the battlefield and stocked
/// libraries; `setup` adds the rest before the game starts.
fn keeper_table(
    name: &str,
    text: &str,
    setup: impl FnOnce(&mut GameScenario),
) -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let keeper = sc.add_creature_from_oracle(P0, name, 1, 2, text).id();
    setup(&mut sc);
    sc.with_library_top(P0, &["Plains"; 20]);
    sc.with_library_top(P1, &["Island"; 20]);
    sc.with_library_top(P2, &["Swamp"; 20]);
    (sc.build(), keeper)
}

fn set_life(runner: &mut GameRunner, player: engine::types::player::PlayerId, life: i32) {
    runner.state_mut().players[player.0 as usize].life = life;
}

fn player_life(runner: &GameRunner, player: engine::types::player::PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

/// Activates the Keeper's ability, answering each target prompt with `pick`
/// (slot index, legal targets → choice), and returns the legal targets each
/// prompt offered. Stops with the ability on the stack.
fn activate_keeper(
    runner: &mut GameRunner,
    keeper: ObjectId,
    mana: ManaType,
    mut pick: impl FnMut(
        usize,
        &[engine::types::ability::TargetRef],
    ) -> engine::types::ability::TargetRef,
) -> Vec<Vec<engine::types::ability::TargetRef>> {
    use engine::types::game_state::CastPaymentMode;

    fund(runner, &[mana]);
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: keeper,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut offered = Vec::new();
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { target_slots, .. } => {
                let slot = offered.len().min(target_slots.len() - 1);
                let legal = target_slots[slot].legal_targets.clone();
                let choice = pick(offered.len(), &legal);
                offered.push(legal);
                act(
                    runner,
                    GameAction::ChooseTarget {
                        target: Some(choice),
                    },
                );
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt while activating: {other:?}"),
        }
    }
    assert!(
        !runner.state().stack.is_empty(),
        "the ability is on the stack"
    );
    offered
}

/// CR 601.2c + CR 602.2b: the targets the activation announced, read off the
/// ability on top of the stack (a lone legal target is chosen without a prompt).
fn announced_targets(runner: &GameRunner) -> Vec<engine::types::ability::TargetRef> {
    runner
        .state()
        .stack
        .last()
        .and_then(|entry| entry.ability())
        .map(|ability| ability.targets.clone())
        .expect("an ability on the stack")
}

fn activation_refused(runner: &mut GameRunner, keeper: ObjectId, mana: ManaType) -> bool {
    use engine::types::game_state::CastPaymentMode;

    fund(runner, &[mana]);
    let refused = runner
        .act(GameAction::ActivateAbility {
            source_id: keeper,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err();
    refused && runner.state().stack.is_empty()
}

/// CR 601.2c + CR 602.2b: only an opponent with more life than P0 can be
/// chosen (P1 at 20; not P2 at 5). The comparison is fixed to the moment of
/// activation: P1 dropping below P0 before resolution does not make the target
/// illegal (CR 608.2b; ruling), and P0 gains 3 life.
#[test]
fn keeper_of_the_light_targets_a_richer_opponent_checked_only_on_activation() {
    use engine::types::ability::TargetRef;

    let (mut runner, keeper) = keeper_table("Keeper of the Light", KEEPER_LIGHT, |_| {});
    set_life(&mut runner, P0, 10);
    set_life(&mut runner, P2, 5);
    let offered = activate_keeper(&mut runner, keeper, ManaType::White, |_, legal| {
        legal[0].clone()
    });
    if let Some(first) = offered.first() {
        assert_eq!(first, &vec![TargetRef::Player(P1)], "only P1 has more life");
    }
    assert_eq!(
        announced_targets(&runner),
        vec![TargetRef::Player(P1)],
        "the only opponent the comparison admits"
    );
    set_life(&mut runner, P1, 4);
    settle(&mut runner);
    assert_eq!(player_life(&runner, P0), 13, "the ability still resolves");
}

/// Control: nobody has more life than P0, so the ability has no legal target
/// and can't be activated (CR 601.2c + CR 602.2b).
#[test]
fn keeper_of_the_light_cannot_be_activated_without_a_richer_opponent() {
    let (mut runner, keeper) = keeper_table("Keeper of the Light", KEEPER_LIGHT, |_| {});
    set_life(&mut runner, P1, 20);
    set_life(&mut runner, P2, 7);
    assert!(activation_refused(&mut runner, keeper, ManaType::White));
    assert_eq!(player_life(&runner, P0), 20);
}

/// "That player" is the chosen opponent: P2 (more life than P0) takes 2; P1
/// (less life) could not be chosen and takes nothing.
#[test]
fn keeper_of_the_flame_deals_two_to_the_chosen_richer_opponent() {
    use engine::types::ability::TargetRef;

    let (mut runner, keeper) = keeper_table("Keeper of the Flame", KEEPER_FLAME, |_| {});
    set_life(&mut runner, P0, 12);
    set_life(&mut runner, P1, 9);
    set_life(&mut runner, P2, 15);
    let offered = activate_keeper(&mut runner, keeper, ManaType::Red, |_, legal| {
        legal[0].clone()
    });
    if let Some(first) = offered.first() {
        assert_eq!(first, &vec![TargetRef::Player(P2)]);
    }
    assert_eq!(
        announced_targets(&runner),
        vec![TargetRef::Player(P2)],
        "the only opponent the comparison admits"
    );
    settle(&mut runner);
    assert_eq!(player_life(&runner, P2), 13);
    assert_eq!(player_life(&runner, P1), 9);
    assert_eq!(player_life(&runner, P0), 12);
}

/// "At least two more cards in hand than you": P0 holds 1 card, P1 holds 3
/// (legal) and P2 holds 2 (one short). P0 draws a card.
#[test]
fn keeper_of_the_mind_needs_an_opponent_with_two_more_cards_in_hand() {
    use engine::types::ability::TargetRef;

    let (mut runner, keeper) = keeper_table("Keeper of the Mind", KEEPER_MIND, |sc| {
        sc.add_creature_to_hand(P0, "Own Card", 1, 1);
        for name in ["Rival A", "Rival B", "Rival C"] {
            sc.add_creature_to_hand(P1, name, 1, 1);
        }
        for name in ["Distant A", "Distant B"] {
            sc.add_creature_to_hand(P2, name, 1, 1);
        }
    });
    let offered = activate_keeper(&mut runner, keeper, ManaType::Blue, |_, legal| {
        legal[0].clone()
    });
    if let Some(first) = offered.first() {
        assert_eq!(first, &vec![TargetRef::Player(P1)]);
    }
    assert_eq!(
        announced_targets(&runner),
        vec![TargetRef::Player(P1)],
        "the only opponent the comparison admits"
    );
    settle(&mut runner);
    assert_eq!(hand_size(&runner), 2, "P0 drew a card");
}

/// Control: with P1 at exactly one more card than P0 and P2 at the same count,
/// no opponent qualifies.
#[test]
fn keeper_of_the_mind_refuses_an_opponent_only_one_card_ahead() {
    let (mut runner, keeper) = keeper_table("Keeper of the Mind", KEEPER_MIND, |sc| {
        sc.add_creature_to_hand(P0, "Own Card", 1, 1);
        for name in ["Rival A", "Rival B"] {
            sc.add_creature_to_hand(P1, name, 1, 1);
        }
        sc.add_creature_to_hand(P2, "Distant A", 1, 1);
    });
    assert!(activation_refused(&mut runner, keeper, ManaType::Blue));
}

/// "Controls more creatures than you": P0 controls the Keeper (1), P1 controls
/// 2 (legal), P2 controls 1. P0 creates a 2/2 green Beast.
#[test]
fn keeper_of_the_beasts_needs_an_opponent_with_more_creatures() {
    use engine::types::ability::TargetRef;

    let (mut runner, keeper) = keeper_table("Keeper of the Beasts", KEEPER_BEASTS, |sc| {
        sc.add_creature(P1, "Rival Bear", 2, 2);
        sc.add_creature(P1, "Rival Elk", 2, 2);
        sc.add_creature(P2, "Distant Bear", 2, 2);
    });
    let offered = activate_keeper(&mut runner, keeper, ManaType::Green, |_, legal| {
        legal[0].clone()
    });
    if let Some(first) = offered.first() {
        assert_eq!(first, &vec![TargetRef::Player(P1)]);
    }
    assert_eq!(
        announced_targets(&runner),
        vec![TargetRef::Player(P1)],
        "the only opponent the comparison admits"
    );
    settle(&mut runner);
    let beasts: Vec<_> = runner
        .state()
        .battlefield
        .iter()
        .filter_map(|id| runner.state().objects.get(id))
        .filter(|obj| obj.controller == P0 && obj.name == "Beast")
        .collect();
    assert_eq!(beasts.len(), 1);
    assert_eq!((beasts[0].power, beasts[0].toughness), (Some(2), Some(2)));
}

/// Control: P0 controls the Keeper and a Bear (2); P1 controls 2 and P2 controls
/// 1, so no opponent controls more creatures and the ability can't be activated.
#[test]
fn keeper_of_the_beasts_refuses_when_no_opponent_controls_more_creatures() {
    let (mut runner, keeper) = keeper_table("Keeper of the Beasts", KEEPER_BEASTS, |sc| {
        sc.add_creature(P0, "Home Bear", 2, 2);
        sc.add_creature(P1, "Rival Bear", 2, 2);
        sc.add_creature(P1, "Rival Elk", 2, 2);
        sc.add_creature(P2, "Distant Bear", 2, 2);
    });
    assert!(activation_refused(&mut runner, keeper, ManaType::Green));
}

/// "At least two fewer creature cards in their graveyard than you": P0 has 3
/// creature cards in its graveyard, P1 has 1 (legal) and P2 has 2. The second
/// target is a nonblack creature that player controls: P1's white creature,
/// not P1's black one nor P2's.
#[test]
fn keeper_of_the_dead_destroys_a_nonblack_creature_of_the_chosen_opponent() {
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaColor;

    let mut ids = Vec::new();
    let (mut runner, keeper) = keeper_table("Keeper of the Dead", KEEPER_DEAD, |sc| {
        for name in ["Dead A", "Dead B", "Dead C"] {
            sc.add_creature_to_graveyard(P0, name, 1, 1);
        }
        sc.add_creature_to_graveyard(P1, "Rival Dead", 1, 1);
        for name in ["Distant Dead A", "Distant Dead B"] {
            sc.add_creature_to_graveyard(P2, name, 1, 1);
        }
        ids.push(
            sc.add_creature(P1, "Rival Knight", 2, 2)
                .with_color(vec![ManaColor::White])
                .id(),
        );
        ids.push(
            sc.add_creature(P1, "Rival Shade", 2, 2)
                .with_color(vec![ManaColor::Black])
                .id(),
        );
        ids.push(
            sc.add_creature(P2, "Distant Knight", 2, 2)
                .with_color(vec![ManaColor::White])
                .id(),
        );
    });
    let (knight, shade, distant) = (ids[0], ids[1], ids[2]);
    let offered = activate_keeper(&mut runner, keeper, ManaType::Black, |slot, legal| {
        if slot == 0 {
            TargetRef::Player(P1)
        } else {
            assert!(legal.contains(&TargetRef::Object(knight)));
            TargetRef::Object(knight)
        }
    });
    if offered.len() == 2 {
        assert_eq!(offered[0], vec![TargetRef::Player(P1)], "only P1 qualifies");
        assert_eq!(offered[1], vec![TargetRef::Object(knight)]);
    }
    assert_eq!(announced_targets(&runner), vec![TargetRef::Player(P1)]);
    settle(&mut runner);
    assert_eq!(runner.state().objects[&knight].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&shade].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&distant].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Haphazard Bombardment: an untargeted choice of four permanents and a random
// destruction among the ones the intervening-if counted (CR 115.10a, 603.4)
// ---------------------------------------------------------------------------

const HAPHAZARD: &str = "When this enchantment enters, choose four nonenchantment permanents you don't control and put an aim counter on each of them.\nAt the beginning of your end step, if two or more permanents you don't control have an aim counter on them, destroy one of those permanents at random.";

fn aim() -> engine::types::counter::CounterType {
    engine::types::counter::CounterType::Generic("aim".to_string())
}

fn aim_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&aim())
        .copied()
        .unwrap_or(0)
}

fn on_battlefield(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().battlefield.contains(&id)
}

#[test]
fn haphazard_bombardment_puts_aim_counters_on_four_chosen_opposing_nonenchantments() {
    use engine::types::ability::TargetRef;

    let mut sc = GameScenario::new_n_player(3, 38);
    sc.at_phase(Phase::PreCombatMain);
    let mine = sc.add_creature(P0, "Home Guard", 2, 2).id();
    let bear = sc.add_creature(P1, "Rival Bear", 2, 2).id();
    // CR 115.10a: choosing is not targeting, so hexproof does not stop the pick.
    let shade = {
        let mut builder = sc.add_creature(P1, "Rival Shade", 1, 1);
        builder.hexproof();
        builder.id()
    };
    let totem = sc.add_enchantment_from_oracle(P1, "Rival Totem", "").id();
    let giant = sc.add_creature(P2, "Far Giant", 5, 5).id();
    let land = sc.add_land(P2, "Far Field").id();
    let bombardment = sc
        .add_enchantment_to_hand_from_oracle(P0, "Haphazard Bombardment", HAPHAZARD)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 5,
        })
        .id();
    let mut runner = sc.build();
    fund(
        &mut runner,
        &[
            ManaType::Red,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    cast(&mut runner, bombardment);
    let pick = [bear, shade, giant, land];
    let mut offered = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::ChooseObjectsSelection {
                player,
                eligible,
                min,
                max,
                ..
            } => {
                assert_eq!(player, P0, "the enchantment's controller chooses");
                let mut ids: Vec<ObjectId> = eligible
                    .iter()
                    .filter_map(|choice| match choice {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                ids.sort();
                offered = Some((ids, min, max));
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: pick.iter().map(|id| TargetRef::Object(*id)).collect(),
                    },
                );
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let mut expected = pick.to_vec();
    expected.sort();
    assert_eq!(
        offered,
        Some((expected, 4, Some(4))),
        "only the opponents' nonenchantment permanents are offered, four of them"
    );
    for id in pick {
        assert_eq!(
            aim_counters(&runner, id),
            1,
            "each chosen permanent gets an aim counter"
        );
    }
    assert_eq!(aim_counters(&runner, mine), 0);
    assert_eq!(aim_counters(&runner, totem), 0);
}

struct HaphazardTable {
    runner: GameRunner,
    rival_aimed: ObjectId,
    distant_aimed: ObjectId,
    distant_plain: ObjectId,
    own_aimed: ObjectId,
}

/// Haphazard Bombardment on P0's battlefield in P0's second main phase. P1 and
/// P2 each control a creature; `distant_aimed` gets an aim counter only when
/// `two_opposing` is set. P0's own creature always carries one.
fn haphazard_table(two_opposing: bool) -> HaphazardTable {
    let mut sc = GameScenario::new_n_player(3, 38);
    sc.at_phase(Phase::PostCombatMain);
    sc.add_enchantment_from_oracle(P0, "Haphazard Bombardment", HAPHAZARD);
    let own_aimed = sc.add_creature(P0, "Home Guard", 2, 2).id();
    let rival_aimed = sc.add_creature(P1, "Rival Bear", 2, 2).id();
    let distant_aimed = sc.add_creature(P2, "Far Giant", 5, 5).id();
    let distant_plain = sc.add_creature(P2, "Far Wurm", 6, 6).id();
    sc.with_counter(own_aimed, aim(), 1);
    sc.with_counter(rival_aimed, aim(), 1);
    if two_opposing {
        sc.with_counter(distant_aimed, aim(), 1);
    }
    sc.with_library_top(P0, &["Mountain"; 10]);
    sc.with_library_top(P1, &["Island"; 10]);
    sc.with_library_top(P2, &["Swamp"; 10]);
    HaphazardTable {
        runner: sc.build(),
        rival_aimed,
        distant_aimed,
        distant_plain,
        own_aimed,
    }
}

/// Passes priority through P0's end step until P1's turn begins.
fn finish_p0_turn(runner: &mut GameRunner) {
    for _ in 0..80 {
        if runner.state().active_player != P0 {
            return;
        }
        act(runner, GameAction::PassPriority);
    }
    panic!("P0's turn never ended");
}

#[test]
fn haphazard_bombardment_destroys_one_aimed_opposing_permanent_at_random() {
    let mut table = haphazard_table(true);
    finish_p0_turn(&mut table.runner);
    let runner = &table.runner;
    let destroyed = [table.rival_aimed, table.distant_aimed]
        .into_iter()
        .filter(|id| !on_battlefield(runner, *id))
        .count();
    assert_eq!(
        destroyed, 1,
        "exactly one aimed opposing permanent is destroyed"
    );
    assert!(
        on_battlefield(runner, table.distant_plain),
        "a permanent without an aim counter is safe"
    );
    assert!(
        on_battlefield(runner, table.own_aimed),
        "your own aimed permanent is not among them"
    );
}

#[test]
fn haphazard_bombardment_does_nothing_with_one_aimed_opposing_permanent() {
    // Control: P0's own aimed creature does not count, so only one permanent
    // you don't control has an aim counter and the intervening "if" fails.
    let mut table = haphazard_table(false);
    finish_p0_turn(&mut table.runner);
    let runner = &table.runner;
    for id in [
        table.rival_aimed,
        table.distant_aimed,
        table.distant_plain,
        table.own_aimed,
    ] {
        assert!(on_battlefield(runner, id), "nothing is destroyed");
    }
}

// ---------------------------------------------------------------------------
// Clarion Ultimatum: five chosen permanents, a same-name search for each
// (CR 608.2d, CR 701.23a)
// ---------------------------------------------------------------------------

const CLARION: &str = "Choose five permanents you control. For each of those permanents, you may search your library for a card with the same name as that permanent. Put those cards onto the battlefield tapped, then shuffle.";

struct ClarionTable {
    runner: GameRunner,
    clarion: ObjectId,
    own: Vec<ObjectId>,
    rival: ObjectId,
}

fn clarion_table() -> ClarionTable {
    let mut sc = GameScenario::new_n_player(3, 38);
    sc.at_phase(Phase::PreCombatMain);
    let own = vec![
        sc.add_land(P0, "Forest").id(),
        sc.add_land(P0, "Forest").id(),
        sc.add_creature(P0, "Grizzly Bears", 2, 2).id(),
        sc.add_land(P0, "Island").id(),
        sc.add_creature(P0, "Llanowar Elves", 1, 1).id(),
        sc.add_creature(P0, "Wall of Wood", 0, 3).id(),
    ];
    let rival = sc.add_creature(P1, "Rival Bear", 2, 2).id();
    let clarion = sc
        .add_spell_to_hand_from_oracle(P0, "Clarion Ultimatum", false, CLARION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                ManaCostShard::Green,
                ManaCostShard::Green,
                ManaCostShard::White,
                ManaCostShard::White,
                ManaCostShard::White,
                ManaCostShard::Blue,
                ManaCostShard::Blue,
            ],
            generic: 0,
        })
        .id();
    sc.with_library_top(
        P0,
        &[
            "Forest",
            "Swamp",
            "Forest",
            "Grizzly Bears",
            "Llanowar Elves",
            "Swamp",
        ],
    );
    sc.with_library_top(P1, &["Island"; 10]);
    sc.with_library_top(P2, &["Swamp"; 10]);
    let mut runner = sc.build();
    fund(
        &mut runner,
        &[
            ManaType::Green,
            ManaType::Green,
            ManaType::White,
            ManaType::White,
            ManaType::White,
            ManaType::Blue,
            ManaType::Blue,
        ],
    );
    ClarionTable {
        runner,
        clarion,
        own,
        rival,
    }
}

fn names_in(runner: &GameRunner, ids: &[ObjectId]) -> Vec<String> {
    let mut names: Vec<String> = ids
        .iter()
        .map(|id| runner.state().objects[id].name.clone())
        .collect();
    names.sort();
    names
}

/// Casts Clarion Ultimatum, chooses `pick`, and answers each "you may search"
/// with the next entry of `accepts`. Returns the choice bounds and offered
/// objects, and the names offered by each search.
fn play_clarion(
    table: &mut ClarionTable,
    pick: &[ObjectId],
    accepts: &[bool],
) -> (Option<(Vec<ObjectId>, u32, Option<u32>)>, Vec<Vec<String>>) {
    use engine::types::ability::TargetRef;

    let runner = &mut table.runner;
    cast(runner, table.clarion);
    let mut offered = None;
    let mut searches = Vec::new();
    let mut answers = accepts.iter();
    for _ in 0..80 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                return (offered, searches)
            }
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            WaitingFor::ChooseObjectsSelection {
                eligible, min, max, ..
            } => {
                let mut ids: Vec<ObjectId> = eligible
                    .iter()
                    .filter_map(|choice| match choice {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                ids.sort();
                offered = Some((ids, min, max));
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: pick.iter().map(|id| TargetRef::Object(*id)).collect(),
                    },
                );
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                let accept = *answers.next().expect("an answer for each search offer");
                act(runner, GameAction::DecideOptionalEffect { accept });
            }
            WaitingFor::SearchChoice { cards, .. } => {
                searches.push(names_in(runner, &cards));
                let first: Vec<ObjectId> = cards.iter().take(1).copied().collect();
                act(runner, GameAction::SelectCards { cards: first });
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the stack never emptied");
}

fn p0_battlefield_named(runner: &GameRunner, name: &str) -> Vec<ObjectId> {
    runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            let obj = &runner.state().objects[id];
            obj.controller == P0 && obj.name == name
        })
        .collect()
}

#[test]
fn clarion_ultimatum_fetches_a_same_name_card_for_each_chosen_permanent() {
    let mut table = clarion_table();
    let pick: Vec<ObjectId> = table.own[..5].to_vec();
    let (offered, searches) = play_clarion(&mut table, &pick, &[true; 5]);
    let runner = &table.runner;
    let mut eligible = table.own.clone();
    eligible.sort();
    let (ids, min, max) = offered.expect("the caster chooses five permanents");
    assert_eq!((min, max), (5, Some(5)));
    assert_eq!(ids, eligible, "every permanent you control is offered");
    assert!(
        !ids.contains(&table.rival),
        "only permanents you control are offered"
    );
    assert_eq!(
        searches.len(),
        4,
        "the Island's search finds nothing to offer"
    );
    // Each search offers only cards named like its permanent.
    for offered in &searches {
        assert!(
            offered.windows(2).all(|pair| pair[0] == pair[1]),
            "a search offers one name only: {offered:?}"
        );
        assert!(!offered.iter().any(|name| name == "Swamp"));
    }
    assert_eq!(
        p0_battlefield_named(runner, "Forest").len(),
        4,
        "two Forests found"
    );
    assert_eq!(p0_battlefield_named(runner, "Grizzly Bears").len(), 2);
    assert_eq!(p0_battlefield_named(runner, "Llanowar Elves").len(), 2);
    assert_eq!(
        p0_battlefield_named(runner, "Island").len(),
        1,
        "no Island to find"
    );
    for name in ["Forest", "Grizzly Bears", "Llanowar Elves"] {
        let fetched: Vec<ObjectId> = p0_battlefield_named(runner, name)
            .into_iter()
            .filter(|id| !table.own.contains(id))
            .collect();
        assert!(!fetched.is_empty());
        for id in fetched {
            assert!(runner.state().objects[&id].tapped, "{name} enters tapped");
        }
    }
    let library = &runner.state().players[0].library;
    assert_eq!(
        library
            .iter()
            .filter(|id| runner.state().objects[*id].name == "Swamp")
            .count(),
        2,
        "unrelated cards stay in the library"
    );
}

#[test]
fn clarion_ultimatum_declined_searches_fetch_nothing() {
    // Control: every "you may search" is declined, so nothing enters.
    let mut table = clarion_table();
    let pick: Vec<ObjectId> = table.own[..5].to_vec();
    let (_, searches) = play_clarion(&mut table, &pick, &[false; 5]);
    let runner = &table.runner;
    assert!(searches.is_empty(), "no search is made");
    assert_eq!(p0_battlefield_named(runner, "Forest").len(), 2);
    assert_eq!(p0_battlefield_named(runner, "Grizzly Bears").len(), 1);
    assert_eq!(runner.state().players[0].library.len(), 6);
}

// ---------------------------------------------------------------------------
// Eumidian Wastewaker: every seat chooses discard or sacrifice, then all act
// (CR 101.4, CR 608.2d)
// ---------------------------------------------------------------------------

const WASTEWAKER: &str = "Whenever this creature attacks, you and defending player each discard a card or sacrifice a permanent. You draw a card for each land card put into a graveyard this way.\nEncore {6}{B}{B} ({6}{B}{B}, Exile this card from your graveyard: For each opponent, create a token copy that attacks that opponent this turn if able. They gain haste. Sacrifice them at the beginning of the next end step. Activate only as a sorcery.)";

struct WastewakerTable {
    runner: GameRunner,
    wastewaker: ObjectId,
    p0_land_card: ObjectId,
    p0_spell_card: ObjectId,
    p1_land_card: Option<ObjectId>,
    p1_bears: ObjectId,
    p1_plains: ObjectId,
    p2_card: ObjectId,
    p2_land: ObjectId,
}

/// Three players. P0 attacks P1 with Eumidian Wastewaker. P0 holds a land card
/// and a nonland card; P1 holds a land card (unless `p1_empty_hand`) and
/// controls a creature and a land; P2 is not defending.
fn wastewaker_table(p1_empty_hand: bool) -> WastewakerTable {
    let mut sc = GameScenario::new_n_player(3, 38);
    sc.at_phase(Phase::PreCombatMain);
    let wastewaker = sc
        .add_creature_from_oracle(P0, "Eumidian Wastewaker", 4, 4, WASTEWAKER)
        .id();
    sc.add_land(P0, "Swamp");
    let p0_land_card = sc.add_land_to_hand(P0, "Mountain").id();
    let p0_spell_card = sc.add_bolt_to_hand(P0);
    let p1_land_card = (!p1_empty_hand).then(|| sc.add_land_to_hand(P1, "Island").id());
    let p1_bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let p1_plains = sc.add_land(P1, "Plains").id();
    let p2_card = sc.add_land_to_hand(P2, "Forest").id();
    let p2_land = sc.add_land(P2, "Forest").id();
    sc.with_library_top(P0, &["Swamp"; 10]);
    sc.with_library_top(P1, &["Island"; 10]);
    sc.with_library_top(P2, &["Forest"; 10]);
    WastewakerTable {
        runner: sc.build(),
        wastewaker,
        p0_land_card,
        p0_spell_card,
        p1_land_card,
        p1_bears,
        p1_plains,
        p2_card,
        p2_land,
    }
}

/// What a seat does when its turn to answer comes.
#[derive(Clone, Copy)]
enum WasteAnswer {
    Discard(ObjectId),
    Sacrifice(ObjectId),
}

/// Attacks P1 with Wastewaker and answers each seat's prompts with `answers`
/// (P0's, then P1's). `before_p1` runs when P1's first prompt appears. Returns
/// how many option prompts each seat saw (P0, P1).
fn attack_with_wastewaker(
    table: &mut WastewakerTable,
    answers: &[(engine::types::player::PlayerId, WasteAnswer)],
    mut before_p1: impl FnMut(&GameRunner),
) -> Vec<engine::types::player::PlayerId> {
    use engine::game::combat::AttackTarget;
    let runner = &mut table.runner;
    let wastewaker = table.wastewaker;
    let mut option_prompts = Vec::new();
    let mut seen_p1 = false;
    let answer_for = |player| {
        answers
            .iter()
            .find(|(seat, _)| *seat == player)
            .map(|(_, answer)| *answer)
            .unwrap_or_else(|| panic!("no answer for {player:?}"))
    };
    for _ in 0..200 {
        let state = runner.state();
        if state.phase == Phase::CombatDamage || state.phase == Phase::EndCombat {
            return option_prompts;
        }
        let waiting = state.waiting_for.clone();
        let prompted = match &waiting {
            WaitingFor::ChooseOneOfBranch { player, .. }
            | WaitingFor::WardDiscardChoice { player, .. }
            | WaitingFor::WardSacrificeChoice { player, .. } => Some(*player),
            _ => None,
        };
        if prompted == Some(P1) && !seen_p1 {
            seen_p1 = true;
            before_p1(runner);
        }
        let action = match &waiting {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![(wastewaker, AttackTarget::Player(P1))],
                bands: Vec::new(),
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseOneOfBranch {
                player,
                branch_descriptions,
                ..
            } => {
                option_prompts.push(*player);
                let wanted = match answer_for(*player) {
                    WasteAnswer::Discard(_) => "discard",
                    WasteAnswer::Sacrifice(_) => "sacrifice",
                };
                let index = branch_descriptions
                    .iter()
                    .position(|label| label.to_lowercase().contains(wanted))
                    .expect("both options are offered");
                GameAction::ChooseBranch { index }
            }
            WaitingFor::WardDiscardChoice { player, cards, .. } => {
                let WasteAnswer::Discard(card) = answer_for(*player) else {
                    panic!("{player:?} was asked to discard");
                };
                assert!(cards.contains(&card));
                GameAction::SelectCards { cards: vec![card] }
            }
            WaitingFor::WardSacrificeChoice {
                player, permanents, ..
            } => {
                let WasteAnswer::Sacrifice(permanent) = answer_for(*player) else {
                    panic!("{player:?} was asked to sacrifice");
                };
                assert!(permanents.contains(&permanent));
                GameAction::SelectCards {
                    cards: vec![permanent],
                }
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("combat never reached damage");
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

#[test]
fn eumidian_wastewaker_both_choose_before_anything_happens_and_lands_draw() {
    let mut table = wastewaker_table(false);
    let p0_land = table.p0_land_card;
    let p1_plains = table.p1_plains;
    let hand_before = table.runner.state().players[0].hand.len();
    let prompted = attack_with_wastewaker(
        &mut table,
        &[
            (P0, WasteAnswer::Discard(p0_land)),
            (P1, WasteAnswer::Sacrifice(p1_plains)),
        ],
        |runner| {
            // CR 101.4: P0's choice is made but nothing has happened yet.
            assert_eq!(runner.state().objects[&p0_land].zone, Zone::Hand);
        },
    );
    let runner = &table.runner;
    assert_eq!(
        prompted,
        vec![P0, P1],
        "each seat chooses its own option, APNAP"
    );
    assert_eq!(zone_of(runner, p0_land), Zone::Graveyard);
    assert_eq!(zone_of(runner, p1_plains), Zone::Graveyard);
    assert_eq!(zone_of(runner, table.p1_bears), Zone::Battlefield);
    assert_eq!(zone_of(runner, table.p0_spell_card), Zone::Hand);
    // Two land cards went to graveyards: P0 drew two (and discarded one).
    assert_eq!(runner.state().players[0].hand.len(), hand_before - 1 + 2);
    // P2 is not defending and does nothing.
    assert_eq!(zone_of(runner, table.p2_card), Zone::Hand);
    assert_eq!(zone_of(runner, table.p2_land), Zone::Battlefield);
    assert_eq!(
        zone_of(runner, table.p1_land_card.expect("P1 holds a card")),
        Zone::Hand
    );
}

#[test]
fn eumidian_wastewaker_draws_nothing_for_nonland_cards() {
    // Control: a nonland discard and a creature sacrifice draw nothing.
    let mut table = wastewaker_table(false);
    let bolt = table.p0_spell_card;
    let bears = table.p1_bears;
    let hand_before = table.runner.state().players[0].hand.len();
    attack_with_wastewaker(
        &mut table,
        &[
            (P0, WasteAnswer::Discard(bolt)),
            (P1, WasteAnswer::Sacrifice(bears)),
        ],
        |_| {},
    );
    let runner = &table.runner;
    assert_eq!(zone_of(runner, bolt), Zone::Graveyard);
    assert_eq!(zone_of(runner, bears), Zone::Graveyard);
    assert_eq!(runner.state().players[0].hand.len(), hand_before - 1);
}

#[test]
fn eumidian_wastewaker_defender_with_no_hand_must_sacrifice() {
    let mut table = wastewaker_table(true);
    let p0_land = table.p0_land_card;
    let plains = table.p1_plains;
    let hand_before = table.runner.state().players[0].hand.len();
    let prompted = attack_with_wastewaker(
        &mut table,
        &[
            (P0, WasteAnswer::Discard(p0_land)),
            (P1, WasteAnswer::Sacrifice(plains)),
        ],
        |_| {},
    );
    let runner = &table.runner;
    // P1 can't discard, so it is offered no option, only the sacrifice.
    assert_eq!(prompted, vec![P0]);
    assert_eq!(zone_of(runner, plains), Zone::Graveyard);
    assert_eq!(runner.state().players[0].hand.len(), hand_before - 1 + 2);
}

#[test]
fn eumidian_wastewaker_counts_both_discarded_land_cards() {
    let mut table = wastewaker_table(false);
    let p0_land = table.p0_land_card;
    let p1_land = table.p1_land_card.expect("P1 holds a land card");
    let hand_before = table.runner.state().players[0].hand.len();
    attack_with_wastewaker(
        &mut table,
        &[
            (P0, WasteAnswer::Discard(p0_land)),
            (P1, WasteAnswer::Discard(p1_land)),
        ],
        |_| {},
    );
    let runner = &table.runner;
    assert_eq!(zone_of(runner, p0_land), Zone::Graveyard);
    assert_eq!(zone_of(runner, p1_land), Zone::Graveyard);
    assert_eq!(runner.state().players[0].hand.len(), hand_before - 1 + 2);
}

#[test]
fn eumidian_wastewaker_does_not_count_a_sacrificed_land_token() {
    // Ruling: a sacrificed land token is not a land card in a graveyard.
    let mut table = wastewaker_table(true);
    let p0_spell = table.p0_spell_card;
    let plains = table.p1_plains;
    table
        .runner
        .state_mut()
        .objects
        .get_mut(&plains)
        .unwrap()
        .is_token = true;
    let hand_before = table.runner.state().players[0].hand.len();
    attack_with_wastewaker(
        &mut table,
        &[
            (P0, WasteAnswer::Discard(p0_spell)),
            (P1, WasteAnswer::Sacrifice(plains)),
        ],
        |_| {},
    );
    let runner = &table.runner;
    assert!(!runner.state().battlefield.contains(&plains));
    assert_eq!(runner.state().players[0].hand.len(), hand_before - 1);
}

// ---------------------------------------------------------------------------
// Whims of the Fates
// ---------------------------------------------------------------------------

const WHIMS: &str = "Starting with you, each player separates all permanents they control into three piles. Then each player chooses one of their piles at random and sacrifices those permanents. (Piles can be empty.)";

/// Each player's permanents, in seat order.
type SeatPermanents = [Vec<ObjectId>; 3];

/// The three piles of one player: the two set aside and the rest.
type ThreePiles = [Vec<ObjectId>; 3];

/// Three players (P0 casts): P0 controls three creatures, P1 two, P2 one.
fn whims_table(seed: u64) -> (GameRunner, ObjectId, SeatPermanents) {
    let mut scenario = GameScenario::new_n_player(3, seed);
    scenario.at_phase(Phase::PreCombatMain);
    let permanents = [
        ["Ox A", "Ox B", "Ox C"]
            .map(|name| scenario.add_creature(P0, name, 2, 2).id())
            .to_vec(),
        ["Wolf A", "Wolf B"]
            .map(|name| scenario.add_creature(P1, name, 2, 2).id())
            .to_vec(),
        vec![scenario.add_creature(P2, "Elk", 2, 2).id()],
    ];
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Whims of the Fates", false, WHIMS)
        .id();
    (scenario.build(), spell, permanents)
}

/// Cast Whims of the Fates and answer each separation prompt. `plan[seat]`
/// names the first two piles that seat sets aside; the third is the rest.
/// Returns every prompt as (seat, objects left to separate) and checks that
/// nothing is sacrificed before every player has separated.
fn cast_whims(
    runner: &mut GameRunner,
    spell: ObjectId,
    permanents: &SeatPermanents,
    plan: &[[Vec<ObjectId>; 2]; 3],
) -> Vec<(engine::types::player::PlayerId, usize)> {
    cast(runner, spell);
    let mut prompts = Vec::new();
    let mut round = [0usize; 3];
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::SeparatePilesPartition {
                player, eligible, ..
            } => {
                // CR 700.3c: nothing leaves the battlefield while piles form.
                for id in permanents.iter().flatten() {
                    assert_eq!(runner.state().objects[id].zone, Zone::Battlefield);
                }
                let seat = player.0 as usize;
                prompts.push((*player, eligible.len()));
                let pile = plan[seat][round[seat]].clone();
                round[seat] += 1;
                GameAction::SubmitPilePartition { pile_a: pile }
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    prompts
}

/// The piles of each seat under `plan` (third pile = the rest).
fn whims_piles(permanents: &SeatPermanents, plan: &[[Vec<ObjectId>; 2]; 3]) -> [ThreePiles; 3] {
    std::array::from_fn(|seat| {
        let [first, second] = plan[seat].clone();
        let rest = permanents[seat]
            .iter()
            .copied()
            .filter(|id| !first.contains(id) && !second.contains(id))
            .collect();
        [first, second, rest]
    })
}

/// The piles of `piles` whose members are exactly the permanents that left
/// the battlefield: the candidates for the pile picked at random.
fn sacrificed_piles(runner: &GameRunner, piles: &ThreePiles) -> Vec<usize> {
    let gone = |id: &ObjectId| runner.state().objects[id].zone == Zone::Graveyard;
    piles
        .iter()
        .enumerate()
        .filter(|(index, pile)| {
            pile.iter().all(gone)
                && piles
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| other != index)
                    .all(|(_, other)| other.iter().all(|id| !gone(id)))
        })
        .map(|(index, _)| index)
        .collect()
}

fn whims_plan(permanents: &SeatPermanents) -> [[Vec<ObjectId>; 2]; 3] {
    [
        // P0: one creature per pile.
        [vec![permanents[0][0]], vec![permanents[0][1]]],
        // P1: Wolf A, an empty pile, then Wolf B.
        [vec![permanents[1][0]], vec![]],
        // P2: two empty piles, then the Elk.
        [vec![], vec![]],
    ]
}

/// CR 101.4 + CR 700.3a + CR 700.3d: starting with the caster, each player
/// separates all their permanents into three piles (any may be empty); only
/// then is one pile of each player picked, and exactly that pile is sacrificed.
#[test]
fn whims_of_the_fates_each_player_loses_exactly_one_of_three_piles() {
    let (mut runner, spell, permanents) = whims_table(7);
    let plan = whims_plan(&permanents);
    let prompts = cast_whims(&mut runner, spell, &permanents, &plan);
    assert_eq!(
        prompts,
        vec![(P0, 3), (P0, 2), (P1, 2), (P1, 1), (P2, 1), (P2, 1)],
        "each player sets aside two piles from what is left, in turn order from the caster"
    );
    for (seat, piles) in whims_piles(&permanents, &plan).iter().enumerate() {
        let picked = sacrificed_piles(&runner, piles);
        assert!(
            !picked.is_empty(),
            "seat {seat}: what was sacrificed must be exactly one of its piles {piles:?}"
        );
    }
}

/// CR 700.3: the pile is picked at random among all THREE piles — across
/// games, each of the caster's three piles is the one sacrificed, and never
/// more than one.
#[test]
fn whims_of_the_fates_picks_any_of_the_three_piles() {
    let mut seen = [false; 3];
    for seed in 0..48 {
        let (mut runner, spell, permanents) = whims_table(seed);
        let plan = whims_plan(&permanents);
        cast_whims(&mut runner, spell, &permanents, &plan);
        let caster_piles = &whims_piles(&permanents, &plan)[0];
        let picked = sacrificed_piles(&runner, caster_piles);
        assert_eq!(
            picked.len(),
            1,
            "seed {seed}: one creature pile is sacrificed"
        );
        seen[picked[0]] = true;
    }
    assert_eq!(seen, [true; 3], "every pile can be the one picked");
}

/// Control: a player who puts every permanent in one pile keeps them all or
/// loses them all — the permanents are never picked one by one.
#[test]
fn whims_of_the_fates_one_full_pile_is_kept_or_lost_whole() {
    let mut outcomes = std::collections::HashSet::new();
    for seed in 0..24 {
        let (mut runner, spell, permanents) = whims_table(seed);
        let plan = [
            [permanents[0].clone(), vec![]],
            [vec![], vec![]],
            [vec![], vec![]],
        ];
        cast_whims(&mut runner, spell, &permanents, &plan);
        let lost = permanents[0]
            .iter()
            .filter(|id| runner.state().objects[*id].zone == Zone::Graveyard)
            .count();
        assert!(lost == 0 || lost == 3, "seed {seed}: lost {lost} of 3");
        outcomes.insert(lost);
    }
    assert_eq!(
        outcomes.len(),
        2,
        "the full pile is sometimes kept, sometimes lost"
    );
}
