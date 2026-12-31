//! Cobertura 30/12, faixa A (jogadores e escolhas), bloco 36: cartas da triagem
//! jogadas pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::attack_target::AttackTarget;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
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

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn mana(kind: ManaType) -> ManaUnit {
    ManaUnit::new(kind, ObjectId(0), false, vec![])
}

fn fund(runner: &mut GameRunner, kinds: &[ManaType]) {
    for kind in kinds {
        let _ = runner.state_mut().add_mana_to_pool(P0, mana(*kind));
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId, targets: Vec<ObjectId>) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets,
            payment_mode: Default::default(),
        },
    );
}

fn hand_size(runner: &GameRunner) -> usize {
    runner.state().players[0].hand.len()
}

/// Pass priority, declining combat, until P0's precombat main of a later turn.
fn advance_to_next_p0_main(runner: &mut GameRunner, after_turn: u32) {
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
// Lifestream's Blessing: X measured as the spell is cast
// ---------------------------------------------------------------------------

const LIFESTREAM: &str = "Draw X cards, where X is the greatest power among creatures you controlled as you cast this spell. If this spell was cast from exile, you gain twice X life.\nForetell {4}{G} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)";

struct LifestreamTable {
    runner: GameRunner,
    blessing: ObjectId,
    giant: ObjectId,
    murder: ObjectId,
}

/// P0 controls a 2/2 and a 5/5, holds Lifestream's Blessing and a free
/// "Destroy target creature." instant; both libraries are stocked.
fn lifestream_table() -> LifestreamTable {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let blessing = sc
        .add_spell_to_hand_from_oracle(P0, "Lifestream's Blessing", true, LIFESTREAM)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 4,
        })
        .id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.add_creature(P0, "Small Bear", 2, 2);
    let giant = sc.add_creature(P0, "Hill Giant", 5, 5).id();
    sc.add_creature(P1, "Rival Colossus", 9, 9);
    sc.with_library_top(P0, &["Island"; 12]);
    sc.with_library_top(P1, &["Forest"; 12]);
    LifestreamTable {
        runner: sc.build(),
        blessing,
        giant,
        murder,
    }
}

const GREEN_SIX: [ManaType; 6] = [
    ManaType::Green,
    ManaType::Green,
    ManaType::Colorless,
    ManaType::Colorless,
    ManaType::Colorless,
    ManaType::Colorless,
];

/// Cast from the hand: X is the greatest power among P0's creatures (5, not
/// the opponent's 9), and a spell not cast from exile gains no life.
#[test]
fn lifestreams_blessing_from_hand_draws_greatest_power_and_gains_no_life() {
    let LifestreamTable {
        mut runner,
        blessing,
        ..
    } = lifestream_table();
    let hand = hand_size(&runner);
    fund(&mut runner, &GREEN_SIX);
    cast(&mut runner, blessing, vec![]);
    settle(&mut runner);
    assert_eq!(zone(&runner, blessing), Zone::Graveyard);
    // The Blessing left the hand; five cards came in.
    assert_eq!(hand_size(&runner), hand - 1 + 5);
    assert_eq!(runner.life(P0), 20);
}

/// CR 601.2b + CR 107.3i: X is measured as the spell is cast. The 5/5 dies in
/// response, yet the Blessing still draws five.
#[test]
fn lifestreams_blessing_keeps_x_measured_as_it_was_cast() {
    let LifestreamTable {
        mut runner,
        blessing,
        giant,
        murder,
    } = lifestream_table();
    let hand = hand_size(&runner);
    fund(&mut runner, &GREEN_SIX);
    cast(&mut runner, blessing, vec![]);
    cast(&mut runner, murder, vec![]);
    act(
        &mut runner,
        GameAction::SelectTargets {
            targets: vec![TargetRef::Object(giant)],
        },
    );
    settle(&mut runner);
    assert_eq!(zone(&runner, giant), Zone::Graveyard, "the 5/5 died first");
    assert_eq!(
        hand_size(&runner),
        hand - 2 + 5,
        "X stayed the five measured as the Blessing was cast"
    );
}

/// Foretold, then cast from exile on a later turn: draw X and gain twice X.
#[test]
fn lifestreams_blessing_cast_from_exile_gains_twice_x_life() {
    let LifestreamTable {
        mut runner,
        blessing,
        ..
    } = lifestream_table();
    assert!(
        runner.state().objects[&blessing]
            .keywords
            .iter()
            .any(|k| matches!(k, Keyword::Foretell(_))),
        "the printed Foretell line gives the card foretell"
    );
    let foretell_turn = runner.state().turn_number;
    fund(&mut runner, &[ManaType::Colorless, ManaType::Colorless]);
    let card_id = runner.state().objects[&blessing].card_id;
    act(
        &mut runner,
        GameAction::Foretell {
            object_id: blessing,
            card_id,
        },
    );
    assert_eq!(zone(&runner, blessing), Zone::Exile);
    advance_to_next_p0_main(&mut runner, foretell_turn);
    let hand = hand_size(&runner);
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
    cast(&mut runner, blessing, vec![]);
    settle(&mut runner);
    assert_eq!(zone(&runner, blessing), Zone::Graveyard);
    assert_eq!(hand_size(&runner), hand + 5, "drew X = 5");
    assert_eq!(runner.life(P0), 30, "gained twice X life");
}

// ---------------------------------------------------------------------------
// Sinister Concierge: each card exiled this way gains suspend
// ---------------------------------------------------------------------------

const CONCIERGE: &str = "When this creature dies, you may exile it and put three time counters on it. If you do, exile up to one target creature and put three time counters on it. Each card exiled this way that doesn't have suspend gains suspend. (For each card with suspend, its owner removes a time counter from it at the beginning of their upkeep. When the last is removed, they may cast it without paying its mana cost. Those creature spells have haste.)";

struct ConciergeTable {
    runner: GameRunner,
    concierge: ObjectId,
    ogre: ObjectId,
    drifter: ObjectId,
    murder: ObjectId,
}

/// P0's Sinister Concierge and a free "Destroy target creature."; P1's Ogre and
/// a Drifter that already has suspend.
fn concierge_table() -> ConciergeTable {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let concierge = sc
        .add_creature_from_oracle(P0, "Sinister Concierge", 2, 1, CONCIERGE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 1,
        })
        .id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let ogre = sc
        .add_creature(P1, "Rival Ogre", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let drifter = sc
        .add_creature(P1, "Rival Drifter", 1, 1)
        .with_keyword(Keyword::Suspend {
            count: 2,
            cost: ManaCost::generic(1),
        })
        .id();
    sc.with_library_top(P0, &["Island"; 8]);
    sc.with_library_top(P1, &["Forest"; 8]);
    ConciergeTable {
        runner: sc.build(),
        concierge,
        ogre,
        drifter,
        murder,
    }
}

fn time_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&engine::types::counter::CounterType::Time)
        .copied()
        .unwrap_or(0)
}

/// The card's effective suspend instances where it now is (CR 113.2c).
fn suspend_instances(runner: &GameRunner, id: ObjectId) -> usize {
    engine::game::keywords::effective_keyword_instances(
        runner.state(),
        id,
        engine::types::keywords::KeywordKind::Suspend,
    )
    .len()
}

/// Kill the Concierge and answer its dies trigger: `target` for "up to one
/// target creature", `accept` for "you may exile it".
fn concierge_dies(table: &mut ConciergeTable, target: Option<ObjectId>, accept: bool) {
    let runner = &mut table.runner;
    cast(runner, table.murder, vec![]);
    act(
        runner,
        GameAction::SelectTargets {
            targets: vec![TargetRef::Object(table.concierge)],
        },
    );
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::SelectTargets {
                    targets: target.map(TargetRef::Object).into_iter().collect(),
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

/// CR 702.62a: the Concierge and the creature it takes are exiled with three
/// time counters each and gain suspend; a card that already has suspend does
/// not gain a second instance.
#[test]
fn sinister_concierge_exiles_itself_and_a_creature_with_suspend() {
    let mut table = concierge_table();
    let (concierge, ogre) = (table.concierge, table.ogre);
    concierge_dies(&mut table, Some(ogre), true);
    let runner = &table.runner;
    for id in [concierge, ogre] {
        assert_eq!(zone(runner, id), Zone::Exile, "{id:?} is exiled");
        assert_eq!(
            time_counters(runner, id),
            3,
            "{id:?} has three time counters"
        );
        assert_eq!(suspend_instances(runner, id), 1, "{id:?} has suspend once");
    }
}

/// "Each card exiled this way that doesn't have suspend": a creature that
/// already has suspend keeps its one instance.
#[test]
fn sinister_concierge_does_not_double_an_existing_suspend() {
    let mut table = concierge_table();
    let drifter = table.drifter;
    concierge_dies(&mut table, Some(drifter), true);
    let runner = &table.runner;
    assert_eq!(zone(runner, drifter), Zone::Exile);
    assert_eq!(time_counters(runner, drifter), 3);
    assert_eq!(suspend_instances(runner, drifter), 1, "no second suspend");
}

/// Control: declining leaves the Concierge in the graveyard and takes nothing.
#[test]
fn sinister_concierge_declined_exiles_nothing() {
    let mut table = concierge_table();
    let (concierge, ogre) = (table.concierge, table.ogre);
    concierge_dies(&mut table, Some(ogre), false);
    let runner = &table.runner;
    assert_eq!(zone(runner, concierge), Zone::Graveyard);
    assert_eq!(zone(runner, ogre), Zone::Battlefield);
    assert_eq!(suspend_instances(runner, concierge), 0);
}

/// CR 702.62a + CR 702.62b: the granted suspend works. With its last time
/// counter removed at its owner's upkeep, the Concierge is cast without paying
/// its mana cost and, as a creature spell cast this way, has haste.
#[test]
fn sinister_concierge_granted_suspend_casts_it_with_haste() {
    let mut table = concierge_table();
    let (concierge, ogre) = (table.concierge, table.ogre);
    concierge_dies(&mut table, Some(ogre), true);
    let runner = &mut table.runner;
    runner
        .state_mut()
        .objects
        .get_mut(&concierge)
        .unwrap()
        .counters
        .insert(engine::types::counter::CounterType::Time, 1);
    let turn = runner.state().turn_number;
    for _ in 0..200 {
        if zone(runner, concierge) == Zone::Battlefield && runner.state().stack.is_empty() {
            break;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    assert_eq!(
        zone(runner, concierge),
        Zone::Battlefield,
        "cast from exile"
    );
    assert!(
        runner.state().turn_number > turn,
        "on its owner's next upkeep"
    );
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(
        time_counters(runner, ogre),
        2,
        "P1's card ticked once, at P1's own upkeep in between"
    );
    assert!(
        engine::game::keywords::object_has_effective_keyword_kind(
            runner.state(),
            concierge,
            engine::types::keywords::KeywordKind::Haste,
        ),
        "a creature spell cast this way has haste"
    );
}

// ---------------------------------------------------------------------------
// Summon: Good King Mog XII
// ---------------------------------------------------------------------------

const GOOD_KING_MOG: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\n\
I — Create two 1/2 white Moogle creature tokens with lifelink.\n\
II, III — Whenever you cast a noncreature spell this turn, create a token that's a copy of a non-Saga token you control.\n\
IV — Put two +1/+1 counters on each other Moogle you control.\n\
Flying, lifelink";

struct MogTable {
    runner: GameRunner,
    saga: ObjectId,
    moogle: ObjectId,
    soldier: ObjectId,
    saga_token: ObjectId,
    rival_token: ObjectId,
    opt: ObjectId,
}

const SAGA_TOKEN: &str = "(As this Saga enters and after your draw step, add a lore counter.)\n\
I, II, III — You gain 1 life.";

/// P0's Good King Mog XII sits at one lore counter during P0's draw step; the
/// precombat main's lore counter (CR 714.3c) triggers chapter II. P0 controls
/// a Moogle token, a Soldier token and a Saga token, P1 a token of its own,
/// and P0 holds a noncreature spell.
fn mog_table() -> MogTable {
    use engine::types::counter::CounterType;

    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    let saga = sc
        .add_enchantment_from_oracle(P0, "Summon: Good King Mog XII", GOOD_KING_MOG)
        .as_creature()
        .with_subtypes(vec!["Saga", "Moogle"])
        // CR 714.2: the chapter abilities are read with the Saga subtype in place.
        .from_oracle_text(GOOD_KING_MOG)
        .id();
    sc.with_counter(saga, CounterType::Lore, 1);
    let moogle = sc
        .add_creature(P0, "Moogle", 1, 2)
        .with_subtypes(vec!["Moogle"])
        .with_keyword(Keyword::Lifelink)
        .id();
    let soldier = sc.add_creature(P0, "Soldier", 1, 1).id();
    let saga_token = sc
        .add_enchantment_from_oracle(P0, "Saga Token", SAGA_TOKEN)
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(SAGA_TOKEN)
        .id();
    let rival_token = sc.add_creature(P1, "Rival Spirit", 1, 1).id();
    let opt = sc
        .add_spell_to_hand_from_oracle(P0, "Opt", true, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    sc.with_library_top(P0, &["Top A", "Top B", "Top C"]);
    for seat in [P1, engine::types::player::PlayerId(2)] {
        sc.with_library_top(seat, &["Their A", "Their B"]);
    }
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        for token in [moogle, soldier, saga_token, rival_token] {
            state.objects.get_mut(&token).unwrap().is_token = true;
        }
        let mog = state.objects.get_mut(&saga).unwrap();
        mog.power = Some(4);
        mog.toughness = Some(4);
        mog.base_power = Some(4);
        mog.base_toughness = Some(4);
        state.active_player = P0;
        state.phase = Phase::Draw;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    MogTable {
        runner,
        saga,
        moogle,
        soldier,
        saga_token,
        rival_token,
        opt,
    }
}

/// Tokens P0 controls on the battlefield named `name`.
fn tokens_named(runner: &GameRunner, name: &str) -> usize {
    runner
        .state()
        .objects
        .values()
        .filter(|obj| {
            obj.is_token
                && obj.zone == Zone::Battlefield
                && obj.controller == P0
                && obj.name == name
        })
        .count()
}

/// Passes priority from P0's draw step until the precombat main's stack is
/// empty: the main phase's lore counter triggers the next chapter (CR 714.3c),
/// which resolves.
fn to_precombat_main(runner: &mut GameRunner) {
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. }
                if runner.state().phase == Phase::PreCombatMain
                    && runner.state().stack.is_empty() =>
            {
                return
            }
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            // CR 603.3b: Mog's chapter and the Saga token's chapter trigger
            // together.
            WaitingFor::OrderTriggers { triggers, .. } => act(
                runner,
                GameAction::OrderTriggers {
                    order: (0..triggers.len()).collect(),
                },
            ),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("never reached the precombat main");
}

/// Casts Opt and resolves the stack. When the copy trigger asks which token to
/// copy, records the offered tokens and picks `copy`.
fn cast_opt_copying(table: &mut MogTable, copy: Option<ObjectId>) -> Option<Vec<ObjectId>> {
    use engine::types::ability::TargetRef;

    let runner = &mut table.runner;
    fund(runner, &[ManaType::Blue]);
    cast(runner, table.opt, vec![]);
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
                assert_eq!(player, P0);
                assert_eq!((min, max), (1, Some(1)), "exactly one token");
                offered = Some(
                    eligible
                        .iter()
                        .filter_map(|choice| match choice {
                            TargetRef::Object(id) => Some(*id),
                            TargetRef::Player(_) => None,
                        })
                        .collect(),
                );
                let pick = copy.expect("a copy was offered");
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(pick)],
                    },
                );
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the stack never emptied");
}

/// CR 714.2b + CR 115.1 + CR 608.2d: chapter II sets up "whenever you cast a
/// noncreature spell this turn"; the copy names no target, so the token is
/// chosen as the trigger resolves, among the non-Saga tokens P0 controls only.
/// The copy is a token copy of the chosen one (CR 707.2 + CR 111.1).
#[test]
fn good_king_mog_chapter_ii_copies_the_chosen_non_saga_token() {
    use engine::types::counter::CounterType;

    let mut table = mog_table();
    to_precombat_main(&mut table.runner);
    assert_eq!(
        table.runner.state().objects[&table.saga]
            .counters
            .get(&CounterType::Lore)
            .copied(),
        Some(2)
    );
    assert_eq!(zone(&table.runner, table.saga_token), Zone::Battlefield);
    let soldier = table.soldier;
    let mut offered =
        cast_opt_copying(&mut table, Some(soldier)).expect("the copy asks which token");
    offered.sort();
    let mut expected = vec![table.moogle, table.soldier];
    expected.sort();
    assert_eq!(
        offered, expected,
        "only the non-Saga tokens P0 controls are offered (not the Saga token, \
         not P1's token)"
    );
    let runner = &table.runner;
    assert_eq!(tokens_named(runner, "Soldier"), 2, "the Soldier was copied");
    assert_eq!(tokens_named(runner, "Moogle"), 1);
    assert_eq!(tokens_named(runner, "Saga Token"), 1);
    assert_eq!(zone(runner, table.rival_token), Zone::Battlefield);
    assert_eq!(hand_size(runner), 1, "Opt drew a card");
}

/// CR 707.2 + CR 111.1: copying the Moogle token makes another 1/2 Moogle
/// with lifelink.
#[test]
fn good_king_mog_chapter_ii_copy_keeps_the_copied_moogles_values() {
    let mut table = mog_table();
    to_precombat_main(&mut table.runner);
    let moogle = table.moogle;
    cast_opt_copying(&mut table, Some(moogle)).expect("the copy asks which token");
    let runner = &table.runner;
    let moogles: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|obj| obj.is_token && obj.zone == Zone::Battlefield && obj.name == "Moogle")
        .collect();
    assert_eq!(moogles.len(), 2);
    for obj in moogles {
        assert_eq!((obj.power, obj.toughness), (Some(1), Some(2)));
        assert!(obj.keywords.contains(&Keyword::Lifelink));
    }
}

/// CR 603.7b + CR 714.2b: "this turn" — the copy trigger chapter II set up
/// is gone on a later turn, so an instant P0 casts then copies nothing.
#[test]
fn good_king_mog_chapter_ii_trigger_ends_with_the_turn() {
    let mut table = mog_table();
    to_precombat_main(&mut table.runner);
    let turn = table.runner.state().turn_number;
    // Mog stays at two lore counters only until the next draw step, so the
    // check runs in the opponent's turn, when chapter III cannot trigger.
    for _ in 0..400 {
        let state = table.runner.state();
        if state.active_player == P1
            && state.phase == Phase::PreCombatMain
            && matches!(state.waiting_for, WaitingFor::Priority { player: P0 })
        {
            break;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected prompt {other:?}"),
        };
        act(&mut table.runner, action);
    }
    assert!(table.runner.state().turn_number > turn);
    assert!(
        table.runner.state().delayed_triggers.is_empty(),
        "the delayed trigger ended with its turn"
    );
    assert_eq!(
        cast_opt_copying(&mut table, None),
        None,
        "nothing to choose"
    );
    assert_eq!(tokens_named(&table.runner, "Soldier"), 1);
    assert_eq!(tokens_named(&table.runner, "Moogle"), 1);
}

const CASS: &str = "Vigilance\nWhenever Cass or another creature you control dies, if it was enchanted or equipped, return any number of Aura cards that were attached to it from your graveyard to the battlefield attached to target creature, then attach any number of Equipment that were attached to it to that creature.";
const HOLY_STRENGTH: &str = "Enchant creature\nEnchanted creature gets +1/+2.";

struct CassTable {
    runner: GameRunner,
    cass: ObjectId,
    bearer: ObjectId,
    heir: ObjectId,
    aura: ObjectId,
    stray: ObjectId,
    equipment: ObjectId,
    cass_equipment: ObjectId,
    murder: ObjectId,
}

fn add_aura(sc: &mut GameScenario, name: &str) -> ObjectId {
    sc.add_enchantment_from_oracle(P0, name, HOLY_STRENGTH)
        .with_subtypes(vec!["Aura"])
        .from_oracle_text(HOLY_STRENGTH)
        .id()
}

fn add_equipment(sc: &mut GameScenario, name: &str) -> ObjectId {
    sc.add_creature(P0, name, 0, 0)
        .as_artifact()
        .with_subtypes(vec!["Equipment"])
        .id()
}

/// Three players. P0's Cass is equipped; P0's Bearer is enchanted and equipped;
/// P0's Heir is bare; another Aura card was already in P0's graveyard. P0
/// holds Murder.
fn cass_table() -> CassTable {
    use engine::game::effects::attach::attach_to;
    use engine::types::card_type::CoreType;

    let mut sc = GameScenario::new_n_player(3, 67);
    sc.at_phase(Phase::PreCombatMain);
    let cass = sc
        .add_creature_from_oracle(P0, "Cass, Hand of Vengeance", 2, 3, CASS)
        .id();
    let bearer = sc.add_creature(P0, "Bearer", 2, 2).id();
    let heir = sc.add_creature(P0, "Heir", 1, 1).id();
    sc.add_creature(P1, "Rival", 2, 2);
    let aura = add_aura(&mut sc, "Holy Strength");
    let stray = add_aura(&mut sc, "Stray Strength");
    let equipment = add_equipment(&mut sc, "Bonesplitter");
    let cass_equipment = add_equipment(&mut sc, "Cass's Blade");
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        for id in [equipment, cass_equipment] {
            if let Some(obj) = state.objects.get_mut(&id) {
                obj.card_types
                    .core_types
                    .retain(|t| *t != CoreType::Creature);
            }
        }
        attach_to(state, aura, bearer);
        attach_to(state, equipment, bearer);
        attach_to(state, cass_equipment, cass);
        let mut events = Vec::new();
        engine::game::zones::move_to_zone(state, stray, Zone::Graveyard, &mut events);
    }
    CassTable {
        runner,
        cass,
        bearer,
        heir,
        aura,
        stray,
        equipment,
        cass_equipment,
        murder,
    }
}

/// What the Cass trigger offered: its stack targets, the Aura cards and the
/// Equipment chosen at resolution.
#[derive(Default)]
struct CassOffers {
    hosts: Vec<ObjectId>,
    auras: Vec<ObjectId>,
    equipment: Vec<ObjectId>,
}

/// Murders `victim`, answers the Cass trigger with `host` and takes every
/// offered Aura and Equipment when `take` holds (none otherwise).
fn murder_with_cass(
    table: &mut CassTable,
    victim: ObjectId,
    host: ObjectId,
    take: bool,
) -> CassOffers {
    use engine::types::ability::EffectKind;

    let runner = &mut table.runner;
    fund(runner, &[ManaType::Black, ManaType::Black]);
    cast(runner, table.murder, vec![]);
    let mut offers = CassOffers::default();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return offers,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            WaitingFor::TargetSelection { .. } => act(
                runner,
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(victim)],
                },
            ),
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                assert_eq!(target_slots.len(), 1, "only the host is a target");
                offers.hosts = target_slots[0]
                    .legal_targets
                    .iter()
                    .filter_map(|t| match t {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(host)],
                    },
                );
            }
            WaitingFor::EffectZoneChoice {
                cards, effect_kind, ..
            } => {
                match effect_kind {
                    EffectKind::ChangeZone => offers.auras = cards.clone(),
                    EffectKind::Attach => offers.equipment = cards.clone(),
                    other => panic!("unexpected choice {other:?}"),
                }
                let pick = if take { cards } else { vec![] };
                act(runner, GameAction::SelectCards { cards: pick });
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the stack never emptied");
}

fn attached(runner: &GameRunner, id: ObjectId) -> Option<ObjectId> {
    match runner.state().objects[&id].attached_to {
        Some(engine::game::game_object::AttachTarget::Object(host)) => Some(host),
        _ => None,
    }
}

/// CR 400.7f + CR 603.10a: the dead creature's Aura card (in the graveyard by
/// CR 704.5m) and Equipment (left unattached) are found as they were attached
/// to it. CR 115.1: "target creature" is announced with the trigger; the Aura
/// cards and Equipment carry no "target" and are chosen as it resolves
/// (CR 608.2d). Both end attached to the target.
#[test]
fn cass_returns_the_dead_creatures_aura_and_equipment_onto_the_target() {
    let mut table = cass_table();
    let (bearer, heir) = (table.bearer, table.heir);
    let offers = murder_with_cass(&mut table, bearer, heir, true);
    assert!(
        !offers.hosts.contains(&bearer),
        "the dead creature is no host"
    );
    assert!(offers.hosts.contains(&heir));
    assert_eq!(
        offers.auras,
        vec![table.aura],
        "only the Aura that was on it"
    );
    assert_eq!(
        offers.equipment,
        vec![table.equipment],
        "only the Equipment that was on it, not Cass's own"
    );
    let runner = &table.runner;
    assert_eq!(zone(runner, table.aura), Zone::Battlefield);
    assert_eq!(attached(runner, table.aura), Some(heir));
    assert_eq!(attached(runner, table.equipment), Some(heir));
    assert_eq!(attached(runner, table.cass_equipment), Some(table.cass));
    assert_eq!(zone(runner, table.stray), Zone::Graveyard);
}

/// CR 107.1c: "any number" includes zero — taking nothing leaves the Aura card
/// in the graveyard and the Equipment unattached.
#[test]
fn cass_any_number_may_be_none() {
    let mut table = cass_table();
    let (bearer, heir) = (table.bearer, table.heir);
    let offers = murder_with_cass(&mut table, bearer, heir, false);
    assert_eq!(offers.auras, vec![table.aura]);
    let runner = &table.runner;
    assert_eq!(zone(runner, table.aura), Zone::Graveyard);
    assert_eq!(attached(runner, table.equipment), None);
}

/// CR 603.4: "if it was enchanted or equipped" — a bare creature dying does
/// not trigger Cass at all.
#[test]
fn cass_ignores_a_creature_that_was_neither_enchanted_nor_equipped() {
    let mut table = cass_table();
    let heir = table.heir;
    let offers = murder_with_cass(&mut table, heir, heir, true);
    assert!(offers.hosts.is_empty(), "no trigger, no target");
    assert!(offers.auras.is_empty() && offers.equipment.is_empty());
    assert_eq!(attached(&table.runner, table.equipment), Some(table.bearer));
}

/// CR 400.7f + CR 603.10a: when Cass itself dies, "it" is Cass: its own
/// Equipment moves to the target.
#[test]
fn cass_dying_moves_its_own_equipment() {
    let mut table = cass_table();
    let (cass, heir) = (table.cass, table.heir);
    let offers = murder_with_cass(&mut table, cass, heir, true);
    assert!(offers.auras.is_empty(), "Cass carried no Aura");
    assert_eq!(offers.equipment, vec![table.cass_equipment]);
    assert_eq!(attached(&table.runner, table.cass_equipment), Some(heir));
    assert_eq!(attached(&table.runner, table.equipment), Some(table.bearer));
}
// ---------------------------------------------------------------------------
// Zara, Renegade Recruiter
// ---------------------------------------------------------------------------

const P2: engine::types::player::PlayerId = engine::types::player::PlayerId(2);

/// Plays from the main phase: declares `attacks` when attackers are asked,
/// answers other prompts with `answer` (None = pass/skip what it can), and
/// stops once `done` holds.
fn drive(
    runner: &mut GameRunner,
    attacks: &[(ObjectId, AttackTarget)],
    mut answer: impl FnMut(&GameRunner, &WaitingFor) -> Option<GameAction>,
    done: impl Fn(&engine::types::game_state::GameState) -> bool,
) {
    let mut declared = false;
    for _ in 0..200 {
        if done(runner.state()) {
            return;
        }
        let waiting = runner.state().waiting_for.clone();
        let action = match &waiting {
            WaitingFor::DeclareAttackers { .. } => {
                let attacks = if declared {
                    Vec::new()
                } else {
                    attacks.to_vec()
                };
                declared = true;
                GameAction::DeclareAttackers {
                    attacks,
                    bands: Vec::new(),
                }
            }
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            other => match answer(runner, other) {
                Some(action) => action,
                None => match other {
                    WaitingFor::Priority { .. } => GameAction::PassPriority,
                    other => panic!("unexpected prompt {other:?}"),
                },
            },
        };
        act(runner, action);
    }
    panic!("the game never reached the expected state");
}

const ZARA: &str = "Flying\nWhenever Zara attacks, look at defending player's hand. You may put a creature card from it onto the battlefield under your control tapped and attacking that player or a planeswalker they control. Return that creature to its owner's hand at the beginning of the next end step.";

/// A three-player table where Zara attacks P1: P1 holds a creature card and a
/// noncreature card and controls a planeswalker; P2 holds a creature card and
/// controls a planeswalker.
fn zara_table(
    seed: u64,
) -> (
    GameRunner,
    ObjectId,
    ObjectId,
    ObjectId,
    ObjectId,
    ObjectId,
    ObjectId,
) {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    let zara = sc
        .add_creature(P0, "Zara, Renegade Recruiter", 4, 3)
        .from_oracle_text_with_keywords(&["Flying"], ZARA)
        .id();
    let recruit = sc.add_creature_to_hand(P1, "Hand Recruit", 3, 3).id();
    let hand_spell = sc
        .add_spell_to_hand_from_oracle(
            P1,
            "Hand Shock",
            true,
            "Hand Shock deals 2 damage to any target.",
        )
        .id();
    let other_recruit = sc.add_creature_to_hand(P2, "Other Recruit", 5, 5).id();
    let p1_walker = sc
        .add_planeswalker_from_oracle(P1, "Defending Walker", "Test", 3, "+1: You gain 1 life.")
        .id();
    let p2_walker = sc
        .add_planeswalker_from_oracle(P2, "Other Walker", "Test", 3, "+1: You gain 1 life.")
        .id();
    (
        sc.build(),
        zara,
        recruit,
        hand_spell,
        other_recruit,
        p1_walker,
        p2_walker,
    )
}

/// CR 508.4 + CR 110.2a + CR 603.7: Zara attacks P1; its controller looks at
/// P1's hand and puts P1's creature card onto the battlefield under their own
/// control, tapped and attacking P1 or a planeswalker P1 controls (never P2's
/// planeswalker). P1's noncreature card and P2's creature card are not
/// offered. At the beginning of the next end step the creature returns to
/// P1's hand.
#[test]
fn zara_steals_a_creature_card_from_the_defending_players_hand_until_end_step() {
    let (mut runner, zara, recruit, hand_spell, other_recruit, p1_walker, p2_walker) =
        zara_table(4121);
    let mut offered = Vec::new();
    let mut asked_may = false;
    let mut attack_options = None;
    drive(
        &mut runner,
        &[(zara, AttackTarget::Player(P1))],
        |_, waiting| match waiting {
            WaitingFor::RevealChoice { cards, .. } => {
                offered.extend(cards.iter().copied());
                Some(GameAction::SelectCards {
                    cards: vec![recruit],
                })
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                asked_may = true;
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::EntryAttackTargetChoice { valid_targets, .. } => {
                attack_options = Some(valid_targets.clone());
                Some(GameAction::ChooseEntryAttackTarget {
                    target: AttackTarget::Planeswalker(p1_walker),
                })
            }
            _ => None,
        },
        |state| {
            state
                .combat
                .as_ref()
                .is_some_and(|combat| combat.attackers.iter().any(|a| a.object_id == recruit))
        },
    );
    assert!(offered.contains(&recruit), "{offered:?}");
    assert!(!offered.contains(&hand_spell), "{offered:?}");
    assert!(!offered.contains(&other_recruit), "{offered:?}");
    assert!(asked_may, "\"You may put\" asks Zara's controller");
    let options = attack_options.expect("the entering attacker's choice");
    assert!(options.contains(&AttackTarget::Player(P1)), "{options:?}");
    assert!(
        options.contains(&AttackTarget::Planeswalker(p1_walker)),
        "{options:?}"
    );
    assert!(
        !options.contains(&AttackTarget::Planeswalker(p2_walker)),
        "{options:?}"
    );
    assert!(!options.contains(&AttackTarget::Player(P2)), "{options:?}");
    let state = runner.state();
    let recruit_obj = &state.objects[&recruit];
    assert_eq!(recruit_obj.zone, Zone::Battlefield);
    assert_eq!(recruit_obj.controller, P0);
    assert!(recruit_obj.tapped);
    let attack = state
        .combat
        .as_ref()
        .and_then(|combat| combat.attackers.iter().find(|a| a.object_id == recruit))
        .expect("attacking");
    assert_eq!(attack.defending_player, P1);
    assert_eq!(attack.attack_target, AttackTarget::Planeswalker(p1_walker));

    drive(
        &mut runner,
        &[],
        |_, _| None,
        |state| state.objects[&recruit].zone == Zone::Hand,
    );
    assert!(runner.state().players[1].hand.contains(&recruit));
}

/// Control: declining "You may put" leaves the creature card in P1's hand.
#[test]
fn zara_controller_may_decline_to_put_the_creature_card() {
    let (mut runner, zara, recruit, _, _, _, _) = zara_table(4122);
    let mut declined = false;
    drive(
        &mut runner,
        &[(zara, AttackTarget::Player(P1))],
        |_, waiting| match waiting {
            WaitingFor::RevealChoice { .. } => Some(GameAction::SelectCards {
                cards: vec![recruit],
            }),
            WaitingFor::OptionalEffectChoice { .. } => {
                declined = true;
                Some(GameAction::DecideOptionalEffect { accept: false })
            }
            _ => None,
        },
        |state| state.phase == Phase::EndCombat || state.phase == Phase::PostCombatMain,
    );
    assert!(declined);
    let state = runner.state();
    assert_eq!(state.objects[&recruit].zone, Zone::Hand);
    assert!(state.players[1].hand.contains(&recruit));
}

// ---------------------------------------------------------------------------
// The class: "… onto the battlefield tapped and attacking that player"
// ---------------------------------------------------------------------------

const KAALIA: &str = "Flying\nWhenever Kaalia attacks an opponent, you may put an Angel, Demon, or Dragon creature card from your hand onto the battlefield tapped and attacking that opponent.";

const HANS: &str = "Whenever Hans Eriksson attacks, reveal the top card of your library. If it's a creature card, put it onto the battlefield tapped and attacking defending player or a planeswalker they control. Otherwise, put that card into your hand. When you put a creature card onto the battlefield this way, it fights Hans Eriksson.";

fn attacker_of(runner: &GameRunner, id: ObjectId) -> Option<AttackTarget> {
    runner
        .state()
        .combat
        .as_ref()
        .and_then(|combat| combat.attackers.iter().find(|a| a.object_id == id))
        .map(|a| a.attack_target)
}

/// CR 508.4: Kaalia attacks P1 at a three-player table; the Dragon it puts
/// onto the battlefield attacks that opponent, never P2 (no choice is asked,
/// the instruction names one player). P2's planeswalker is never offered.
#[test]
fn kaalia_puts_the_dragon_attacking_the_opponent_kaalia_attacks() {
    let mut sc = GameScenario::new_n_player(3, 4131);
    sc.at_phase(Phase::PreCombatMain);
    let kaalia = sc
        .add_creature(P0, "Kaalia of the Vast", 2, 2)
        .from_oracle_text_with_keywords(&["Flying"], KAALIA)
        .id();
    let dragon = sc
        .add_creature_to_hand(P0, "Hand Dragon", 5, 5)
        .with_subtypes(vec!["Dragon"])
        .id();
    sc.add_planeswalker_from_oracle(P2, "Other Walker", "Test", 3, "+1: You gain 1 life.");
    let mut runner = sc.build();
    let mut entry_choice = false;
    drive(
        &mut runner,
        &[(kaalia, AttackTarget::Player(P1))],
        |_, waiting| match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::EffectZoneChoice { cards, .. } if cards.contains(&dragon) => {
                Some(GameAction::SelectCards {
                    cards: vec![dragon],
                })
            }
            WaitingFor::EntryAttackTargetChoice { .. } => {
                entry_choice = true;
                None
            }
            _ => None,
        },
        |state| state.objects[&dragon].zone == Zone::Battlefield,
    );
    assert!(!entry_choice, "\"that opponent\" names one destination");
    assert!(runner.state().objects[&dragon].tapped);
    assert_eq!(attacker_of(&runner, dragon), Some(AttackTarget::Player(P1)));
}

/// CR 508.4 + CR 701.14a: Hans Eriksson attacks P1; the revealed creature
/// enters tapped and attacking P1 or a planeswalker P1 controls (P2 and P2's
/// planeswalker are not offered), then fights Hans.
#[test]
fn hans_eriksson_puts_the_creature_attacking_defending_player_or_their_planeswalker() {
    let mut sc = GameScenario::new_n_player(3, 4132);
    sc.at_phase(Phase::PreCombatMain);
    let hans = sc
        .add_creature_from_oracle(P0, "Hans Eriksson", 1, 4, HANS)
        .id();
    let top = sc.add_creature_to_library_top(P0, "Top Beast", 3, 3).id();
    let p1_walker = sc
        .add_planeswalker_from_oracle(P1, "Defending Walker", "Test", 3, "+1: You gain 1 life.")
        .id();
    let p2_walker = sc
        .add_planeswalker_from_oracle(P2, "Other Walker", "Test", 3, "+1: You gain 1 life.")
        .id();
    let mut runner = sc.build();
    let mut options = None;
    drive(
        &mut runner,
        &[(hans, AttackTarget::Player(P1))],
        |_, waiting| match waiting {
            WaitingFor::EntryAttackTargetChoice { valid_targets, .. } => {
                options = Some(valid_targets.clone());
                Some(GameAction::ChooseEntryAttackTarget {
                    target: AttackTarget::Planeswalker(p1_walker),
                })
            }
            _ => None,
        },
        |state| {
            state.objects[&top].zone == Zone::Battlefield
                && state.stack.is_empty()
                && matches!(state.waiting_for, WaitingFor::Priority { .. })
        },
    );
    let options = options.expect("P0 chooses between P1 and P1's planeswalker");
    assert_eq!(
        options.len(),
        2,
        "only P1 and P1's planeswalker: {options:?}"
    );
    assert!(options.contains(&AttackTarget::Player(P1)));
    assert!(options.contains(&AttackTarget::Planeswalker(p1_walker)));
    assert!(!options.contains(&AttackTarget::Planeswalker(p2_walker)));
    assert_eq!(
        attacker_of(&runner, top),
        Some(AttackTarget::Planeswalker(p1_walker))
    );
    // CR 701.14a: it fights Hans: 3 damage to Hans (1/4), 1 damage to it.
    assert_eq!(runner.state().objects[&hans].damage_marked, 3);
    assert_eq!(runner.state().objects[&top].damage_marked, 1);
}

/// Control: a noncreature card on top goes to the hand; nothing fights.
#[test]
fn hans_eriksson_puts_a_noncreature_card_into_the_hand() {
    let mut sc = GameScenario::new_n_player(3, 4133);
    sc.at_phase(Phase::PreCombatMain);
    let hans = sc
        .add_creature_from_oracle(P0, "Hans Eriksson", 1, 4, HANS)
        .id();
    let top = sc.add_card_to_library_top(P0, "Top Rock");
    let mut runner = sc.build();
    drive(
        &mut runner,
        &[(hans, AttackTarget::Player(P1))],
        |_, _| None,
        |state| state.objects[&top].zone == Zone::Hand && state.stack.is_empty(),
    );
    assert_eq!(runner.state().objects[&hans].damage_marked, 0);
    assert!(runner.state().players[0].hand.contains(&top));
}

// ---------------------------------------------------------------------------
// Doomsday Confluence {X}{X}{B} Sorcery; verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const DOOMSDAY: &str = "Choose X. You may choose the same mode more than once.\n\
• Each player sacrifices a nonartifact creature of their choice.\n\
• Create a 3/3 black Dalek artifact creature token with menace.\n\
• Each opponent discards a card.";

struct DoomsdayTable {
    runner: GameRunner,
    spell: ObjectId,
    swamps: Vec<ObjectId>,
}

/// Three players. P0 holds Doomsday Confluence and controls `swamps` Swamps;
/// `setup` adds the rest of the table.
fn doomsday_table(swamps: usize, setup: impl FnOnce(&mut GameScenario)) -> DoomsdayTable {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 4207);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Doomsday Confluence", false, DOOMSDAY)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::X, ManaCostShard::Black],
            generic: 0,
        })
        .id();
    let swamps = (0..swamps)
        .map(|_| sc.add_basic_land(P0, ManaColor::Black))
        .collect();
    setup(&mut sc);
    DoomsdayTable {
        runner: sc.build(),
        spell,
        swamps,
    }
}

/// Casts the Confluence and stops at its mode announcement, returning the
/// most modes P0 may choose.
fn doomsday_cast_to_modes(table: &mut DoomsdayTable) -> usize {
    cast(&mut table.runner, table.spell, vec![]);
    match &table.runner.state().waiting_for {
        WaitingFor::ModeChoice { modal, player, .. } => {
            assert_eq!(*player, P0);
            assert!(modal.allow_repeat_modes, "the same mode may repeat");
            modal.max_choices
        }
        other => panic!("expected the mode announcement, got {other:?}"),
    }
}

fn tapped_swamps(table: &DoomsdayTable) -> usize {
    table
        .swamps
        .iter()
        .filter(|id| table.runner.state().objects[*id].tapped)
        .count()
}

fn daleks(runner: &GameRunner) -> Vec<ObjectId> {
    runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| runner.state().objects[id].name == "Dalek")
        .collect()
}

#[test]
fn doomsday_confluence_x_is_the_number_of_modes_chosen() {
    // CR 601.2b + CR 107.3a: "Choose X" — choosing N modes announces X = N,
    // so three Dalek modes cost {3}{3}{B} and no X is asked for separately.
    // CR 700.2d: the same mode may be chosen more than once.
    let mut table = doomsday_table(8, |_| {});
    assert_eq!(
        doomsday_cast_to_modes(&mut table),
        3,
        "eight Swamps pay for at most X = 3 ({{3}}{{3}}{{B}})"
    );
    act(
        &mut table.runner,
        GameAction::SelectModes {
            indices: vec![1, 1, 1],
        },
    );
    settle(&mut table.runner);
    assert_eq!(tapped_swamps(&table), 7, "X = 3 paid {{6}}{{B}}");
    let daleks = daleks(&table.runner);
    assert_eq!(daleks.len(), 3, "the Dalek mode ran three times");
    for dalek in daleks {
        let obj = &table.runner.state().objects[&dalek];
        assert_eq!(obj.controller, P0);
        assert_eq!((obj.power, obj.toughness), (Some(3), Some(3)));
        assert!(obj.has_keyword(&Keyword::Menace));
    }
}

#[test]
fn doomsday_confluence_each_player_sacrifices_and_each_opponent_discards() {
    // Verbatim Oracle, three players: X = 2 with the sacrifice and discard
    // modes. Each player sacrifices a nonartifact creature (an artifact
    // creature survives); each opponent, not the caster, discards a card.
    let mut ids = Vec::new();
    let mut table = doomsday_table(5, |sc| {
        ids.push(sc.add_creature(P0, "Own Bear", 2, 2).id());
        ids.push(sc.add_creature(P1, "Their Bear", 2, 2).id());
        ids.push(
            sc.add_creature(P1, "Their Golem", 2, 2)
                .as_artifact_creature()
                .id(),
        );
        ids.push(sc.add_creature(P2, "Other Bear", 2, 2).id());
        ids.push(sc.add_card_to_hand(P1, "Their Card"));
        ids.push(sc.add_card_to_hand(P2, "Other Card"));
        ids.push(sc.add_card_to_hand(P0, "Own Card"));
    });
    let [mine, p1_bear, p1_golem, p2_bear, p1_card, p2_card, my_card] = ids[..] else {
        unreachable!("seven objects were added");
    };
    assert_eq!(doomsday_cast_to_modes(&mut table), 2);
    act(
        &mut table.runner,
        GameAction::SelectModes {
            indices: vec![0, 2],
        },
    );
    settle(&mut table.runner);
    assert_eq!(tapped_swamps(&table), 5, "X = 2 paid {{4}}{{B}}");
    for (id, owner) in [(mine, "P0"), (p1_bear, "P1"), (p2_bear, "P2")] {
        assert_eq!(
            zone(&table.runner, id),
            Zone::Graveyard,
            "{owner} sacrificed its nonartifact creature"
        );
    }
    assert_eq!(zone(&table.runner, p1_golem), Zone::Battlefield);
    assert_eq!(zone(&table.runner, p1_card), Zone::Graveyard);
    assert_eq!(zone(&table.runner, p2_card), Zone::Graveyard);
    assert_eq!(
        zone(&table.runner, my_card),
        Zone::Hand,
        "the caster discards nothing"
    );
    assert!(daleks(&table.runner).is_empty());
}

#[test]
fn doomsday_confluence_modes_are_capped_by_the_x_the_caster_can_pay() {
    // CR 601.2b + CR 107.3a: three Swamps pay for X = 1 at most, so two
    // modes (X = 2, {2}{2}{B}) can't be announced.
    let mut table = doomsday_table(3, |_| {});
    assert_eq!(doomsday_cast_to_modes(&mut table), 1);
    assert!(
        table
            .runner
            .act(GameAction::SelectModes {
                indices: vec![1, 1]
            })
            .is_err(),
        "two modes would be X = 2"
    );
    act(
        &mut table.runner,
        GameAction::SelectModes { indices: vec![1] },
    );
    settle(&mut table.runner);
    assert_eq!(tapped_swamps(&table), 3, "X = 1 paid {{2}}{{B}}");
    assert_eq!(daleks(&table.runner).len(), 1);
}

#[test]
fn doomsday_confluence_with_no_modes_is_x_zero() {
    // Control: choosing no modes is X = 0, a {B} spell that does nothing.
    let mut table = doomsday_table(2, |_| {});
    doomsday_cast_to_modes(&mut table);
    act(
        &mut table.runner,
        GameAction::SelectModes { indices: vec![] },
    );
    settle(&mut table.runner);
    assert_eq!(tapped_swamps(&table), 1, "X = 0 paid {{B}}");
    assert_eq!(zone(&table.runner, table.spell), Zone::Graveyard);
    assert!(daleks(&table.runner).is_empty());
}

// ---------------------------------------------------------------------------
// Lonis, Cryptozoologist {G}{U} Legendary Creature — Snake Elf Scout 1/2;
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const LONIS: &str = "Whenever another nontoken creature you control enters, investigate.\n\
{T}, Sacrifice X Clues: Target opponent reveals the top X cards of their library. You may put a \
nonland permanent card with mana value X or less from among them onto the battlefield under your \
control. That player puts the rest on the bottom of their library in a random order.";
const CLUE: &str = "{2}, Sacrifice this artifact: Draw a card.";

struct LonisTable {
    runner: GameRunner,
    lonis: ObjectId,
    clues: Vec<ObjectId>,
    /// P2's library, top first: a 2-mana creature, a land, a 3-mana creature.
    bear: ObjectId,
    land: ObjectId,
    ogre: ObjectId,
}

/// Three players. P0 controls Lonis and two Clues; P2's library holds the
/// staged cards on top of a filler card.
fn lonis_table() -> LonisTable {
    let mut sc = GameScenario::new_n_player(3, 4219);
    sc.at_phase(Phase::PreCombatMain);
    let lonis = sc
        .add_creature_from_oracle(P0, "Lonis, Cryptozoologist", 1, 2, LONIS)
        .id();
    let clues = (0..2)
        .map(|_| {
            sc.add_artifact_from_oracle(P0, "Clue", CLUE)
                .with_subtypes(vec!["Clue"])
                .id()
        })
        .collect();
    sc.add_card_to_library_top(P2, "Filler");
    let ogre = sc
        .add_creature_to_library_top(P2, "Their Ogre", 3, 3)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let land = sc.add_land_to_library_top(P2, "Their Land").id();
    let bear = sc
        .add_creature_to_library_top(P2, "Their Bear", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    LonisTable {
        runner: sc.build(),
        lonis,
        clues,
        bear,
        land,
        ogre,
    }
}

/// Activates Lonis with X = `x`, targeting P2, then answers the keep with
/// `keep` (the selectable cards are returned for inspection).
fn lonis_activate(table: &mut LonisTable, x: u32, keep: Vec<ObjectId>) -> Vec<ObjectId> {
    use engine::types::game_state::CastPaymentMode;
    let index = table.runner.state().objects[&table.lonis]
        .abilities
        .iter()
        .position(|ability| ability.cost.is_some())
        .expect("Lonis has an activated ability");
    act(
        &mut table.runner,
        GameAction::ActivateAbility {
            source_id: table.lonis,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut selectable = Vec::new();
    for _ in 0..40 {
        let action = match &table.runner.state().waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Player(P2)),
            },
            // CR 107.3a: sacrificing X Clues announces X.
            WaitingFor::PayCost { choices, .. } => GameAction::SelectCards {
                cards: choices.iter().copied().take(x as usize).collect(),
            },
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => {
                selectable = selectable_cards.clone();
                GameAction::SelectCards {
                    cards: keep.clone(),
                }
            }
            WaitingFor::Priority { .. } if table.runner.state().stack.is_empty() => {
                return selectable;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(&mut table.runner, action);
    }
    panic!("Lonis never finished resolving");
}

#[test]
fn lonis_puts_the_revealed_permanent_onto_the_battlefield_under_your_control() {
    // CR 110.2a: "onto the battlefield under your control" — the opponent's
    // card enters under Lonis's controller; its owner is unchanged. X = 2
    // reveals two cards; the land is not a nonland permanent card, and the
    // rest go to the bottom of that player's library.
    let mut table = lonis_table();
    let bear = table.bear;
    let selectable = lonis_activate(&mut table, 2, vec![bear]);
    assert_eq!(
        selectable,
        vec![table.bear],
        "only the nonland card with MV ≤ 2"
    );
    let state = table.runner.state();
    let bear = &state.objects[&table.bear];
    assert_eq!(bear.zone, Zone::Battlefield);
    assert_eq!(bear.controller, P0, "it enters under your control");
    assert_eq!(bear.owner, P2);
    for clue in &table.clues {
        assert_eq!(
            state.objects[clue].zone,
            Zone::Graveyard,
            "X = 2 Clues sacrificed"
        );
    }
    let library = &state.players[2].library;
    assert_eq!(state.objects[&table.land].zone, Zone::Library);
    assert_eq!(
        library.last().copied(),
        Some(table.land),
        "the unkept revealed card went to the bottom"
    );
    assert_eq!(
        state.objects[&table.ogre].zone,
        Zone::Library,
        "not revealed at X = 2"
    );
}

#[test]
fn lonis_mana_value_cap_is_x_and_the_keep_is_optional() {
    // "with mana value X or less": at X = 1 the 2-mana creature can't be
    // chosen, and "You may" lets the controller keep nothing.
    let mut table = lonis_table();
    let selectable = lonis_activate(&mut table, 1, vec![]);
    assert!(selectable.is_empty(), "MV 2 > X = 1");
    let state = table.runner.state();
    assert_eq!(state.objects[&table.bear].zone, Zone::Library);
    assert_eq!(state.players[2].library.last().copied(), Some(table.bear));
    assert_eq!(state.objects[&table.clues[0]].zone, Zone::Graveyard);
    assert_eq!(
        state.objects[&table.clues[1]].zone,
        Zone::Battlefield,
        "X = 1"
    );
    assert!(state
        .battlefield
        .iter()
        .all(|id| state.objects[id].owner != P2));
}
