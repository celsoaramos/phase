//! MagicFinder coverage, lane C (mec57): cards played through the engine with
//! their real Oracle text, each beside a control case, on a three-player
//! table.

use engine::game::casting::effective_spell_cost;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, PayCostKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Korvold, Gleeful Glutton
// ---------------------------------------------------------------------------

const KORVOLD_GLEEFUL_GLUTTON: &str = "This spell costs {1} less to cast for each card type among permanents you've sacrificed this turn.\nFlying, trample, haste\nWhenever Korvold deals combat damage to a player, put X +1/+1 counters on Korvold and draw X cards, where X is the number of permanent types among cards in your graveyard.";

const SAC_OUTLET: &str = "Sacrifice a permanent: You gain 1 life.";

fn korvold_cost() -> ManaCost {
    ManaCost::Cost {
        shards: vec![
            ManaCostShard::Black,
            ManaCostShard::Red,
            ManaCostShard::Green,
        ],
        generic: 4,
    }
}

struct KorvoldBoard {
    runner: GameRunner,
    korvold: ObjectId,
    outlet: ObjectId,
    artifact_creature: ObjectId,
    enchantment: ObjectId,
    land: ObjectId,
    opponent_outlet: ObjectId,
    opponent_enchantment: ObjectId,
}

/// Three players; P0 in its precombat main phase with Korvold in hand, a
/// sacrifice outlet, an artifact creature, an enchantment and a land. P1 has
/// its own outlet and an enchantment.
fn korvold_board() -> KorvoldBoard {
    let mut s = GameScenario::new_n_player(3, 57);
    s.at_phase(Phase::PreCombatMain);
    let korvold = s
        .add_creature_to_hand_from_oracle(
            P0,
            "Korvold, Gleeful Glutton",
            4,
            4,
            KORVOLD_GLEEFUL_GLUTTON,
        )
        .with_mana_cost(korvold_cost())
        .id();
    let outlet = s
        .add_creature_from_oracle(P0, "Altar Keeper", 1, 1, SAC_OUTLET)
        .id();
    let artifact_creature = s
        .add_creature(P0, "Iron Bot", 1, 1)
        .as_artifact_creature()
        .id();
    let enchantment = s
        .add_enchantment_from_oracle(P0, "Quiet Charm", "Hexproof")
        .id();
    let land = s.add_land(P0, "Plain Ground").id();
    let opponent_outlet = s
        .add_creature_from_oracle(P1, "Rival Altar", 1, 1, SAC_OUTLET)
        .id();
    let opponent_enchantment = s
        .add_enchantment_from_oracle(P1, "Rival Charm", "Hexproof")
        .id();
    KorvoldBoard {
        runner: s.build(),
        korvold,
        outlet,
        artifact_creature,
        enchantment,
        land,
        opponent_outlet,
        opponent_enchantment,
    }
}

/// Activates `outlet` for `player` (who holds priority) and sacrifices
/// `victim` to pay its cost. The ability stays on the stack.
fn sacrifice_with(runner: &mut GameRunner, outlet: ObjectId, victim: ObjectId) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: outlet,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activating the sacrifice outlet must succeed");
    let choices = match &runner.state().waiting_for {
        WaitingFor::PayCost {
            kind: PayCostKind::Sacrifice,
            choices,
            ..
        } => choices.clone(),
        other => panic!("expected a Sacrifice PayCost prompt, got {other:?}"),
    };
    assert!(
        choices.contains(&victim),
        "{victim:?} must be sacrificeable"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![victim],
        })
        .expect("paying the sacrifice cost must succeed");
}

fn resolve(runner: &mut GameRunner) {
    for _ in 0..12 {
        if runner.state().stack.is_empty() {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    panic!("the stack never emptied: {:?}", runner.state().stack);
}

fn korvold_generic(runner: &GameRunner, player: PlayerId, korvold: ObjectId) -> u32 {
    match effective_spell_cost(runner.state(), player, korvold) {
        Some(ManaCost::Cost { shards, generic }) => {
            assert_eq!(
                shards,
                vec![
                    ManaCostShard::Black,
                    ManaCostShard::Red,
                    ManaCostShard::Green
                ],
                "the reduction is generic only"
            );
            generic
        }
        other => panic!("Korvold must be castable with a mana cost, got {other:?}"),
    }
}

/// CR 601.2f + CR 701.21a + CR 205.2a: each card type among the permanents P0
/// sacrificed this turn takes {1} off — an artifact creature is two types, an
/// enchantment a third, a land a fourth — read from what they were as they
/// were sacrificed.
#[test]
fn korvold_costs_one_less_per_card_type_you_sacrificed_this_turn() {
    let mut board = korvold_board();
    let runner = &mut board.runner;
    assert_eq!(korvold_generic(runner, P0, board.korvold), 4);

    sacrifice_with(runner, board.outlet, board.artifact_creature);
    resolve(runner);
    assert_eq!(korvold_generic(runner, P0, board.korvold), 2);

    sacrifice_with(runner, board.outlet, board.enchantment);
    resolve(runner);
    assert_eq!(korvold_generic(runner, P0, board.korvold), 1);

    sacrifice_with(runner, board.outlet, board.land);
    resolve(runner);
    assert_eq!(korvold_generic(runner, P0, board.korvold), 0);
}

/// Control: a card type repeats nothing, and another player's sacrifice is not
/// one "you've sacrificed" — P1 sacrificing its enchantment leaves Korvold's
/// cost where P0's own artifact creature put it.
#[test]
fn korvold_ignores_repeated_types_and_opponents_sacrifices() {
    let mut board = korvold_board();
    let runner = &mut board.runner;
    sacrifice_with(runner, board.outlet, board.artifact_creature);
    // P0 passes with its ability on the stack, so P1 gets priority and
    // sacrifices its own enchantment in response.
    runner.act(GameAction::PassPriority).expect("P0 passes");
    assert_eq!(
        runner.state().waiting_for.acting_player(),
        Some(P1),
        "{:?}",
        runner.state().waiting_for
    );
    sacrifice_with(runner, board.opponent_outlet, board.opponent_enchantment);
    resolve(runner);
    assert_eq!(korvold_generic(runner, P0, board.korvold), 2);
}

// ---------------------------------------------------------------------------
// Valgavoth, Harrower of Souls — "Whenever an opponent loses life for the first
// time during each of their turns, ..." (CR 603.2: the first time is read from
// the turn's history; ruling: if Valgavoth enters after that opponent already
// lost life this turn, a later loss doesn't trigger it.)
// ---------------------------------------------------------------------------

const VALGAVOTH_HARROWER_OF_SOULS: &str = "Flying\nWard—Pay 2 life.\nWhenever an opponent loses life for the first time during each of their turns, put a +1/+1 counter on Valgavoth and draw a card.";

const SELF_DRAIN: &str = "{T}: You lose 1 life.";

const REANIMATOR: &str = "{T}: Return target creature card from your graveyard to the battlefield.";

fn give_priority(runner: &mut GameRunner, player: PlayerId) {
    runner.state_mut().priority_player = player;
    runner.state_mut().waiting_for = WaitingFor::Priority { player };
}

/// Activate `source`'s first ability for its controller and settle the stack,
/// aiming any target choice at `target`.
fn activate_and_settle(
    runner: &mut GameRunner,
    player: PlayerId,
    source: ObjectId,
    target: Option<ObjectId>,
) {
    give_priority(runner, player);
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability can be activated");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                let target = target.expect("no target was expected");
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(target)),
                    })
                    .expect("choose the target");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => return,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the stack never emptied");
}

struct ValgavothBoard {
    runner: GameRunner,
    valgavoth: ObjectId,
    drains: [ObjectId; 2],
    reanimator: ObjectId,
}

/// Three players, during P1's precombat main phase. P1 controls two
/// "{T}: You lose 1 life." artifacts; P0 controls Valgavoth (on the
/// battlefield or in its graveyard) and a reanimation artifact.
fn valgavoth_board(on_battlefield: bool) -> ValgavothBoard {
    let mut s = GameScenario::new_n_player(3, 58);
    s.at_phase(Phase::PreCombatMain);
    let valgavoth = if on_battlefield {
        s.add_creature_from_oracle(
            P0,
            "Valgavoth, Harrower of Souls",
            4,
            5,
            VALGAVOTH_HARROWER_OF_SOULS,
        )
        .id()
    } else {
        let mut card = s.add_creature_to_graveyard(P0, "Valgavoth, Harrower of Souls", 4, 5);
        card.from_oracle_text(VALGAVOTH_HARROWER_OF_SOULS);
        card.id()
    };
    let reanimator = s
        .add_artifact_from_oracle(P0, "Reanimator", REANIMATOR)
        .id();
    let drains = [
        s.add_artifact_from_oracle(P1, "Drain A", SELF_DRAIN).id(),
        s.add_artifact_from_oracle(P1, "Drain B", SELF_DRAIN).id(),
    ];
    s.add_card_to_library_top(P0, "Library Card");
    s.add_card_to_library_top(P0, "Library Card");
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    give_priority(&mut runner, P1);
    ValgavothBoard {
        runner,
        valgavoth,
        drains,
        reanimator,
    }
}

fn plus_counters(runner: &GameRunner, object: ObjectId) -> u32 {
    runner
        .state()
        .objects
        .get(&object)
        .and_then(|object| {
            object
                .counters
                .get(&engine::types::counter::CounterType::Plus1Plus1)
                .copied()
        })
        .unwrap_or(0)
}

/// Control: Valgavoth is on the battlefield all turn. The opponent's first
/// loss of their turn triggers it once; the second loss does not.
#[test]
fn valgavoth_triggers_on_the_opponents_first_loss_of_their_turn_only() {
    let ValgavothBoard {
        mut runner,
        valgavoth,
        drains,
        ..
    } = valgavoth_board(true);
    let hand = runner.state().players[0].hand.len();

    activate_and_settle(&mut runner, P1, drains[0], None);
    assert_eq!(plus_counters(&runner, valgavoth), 1);
    assert_eq!(runner.state().players[0].hand.len(), hand + 1);

    activate_and_settle(&mut runner, P1, drains[1], None);
    assert_eq!(plus_counters(&runner, valgavoth), 1, "second loss");
    assert_eq!(runner.state().players[0].hand.len(), hand + 1);
}

/// Ruling: Valgavoth enters during the opponent's turn after that opponent
/// already lost life, so the opponent's next loss is not their first and
/// doesn't trigger it.
#[test]
fn valgavoth_entering_after_the_first_loss_does_not_trigger() {
    let ValgavothBoard {
        mut runner,
        valgavoth,
        drains,
        reanimator,
    } = valgavoth_board(false);

    activate_and_settle(&mut runner, P1, drains[0], None);
    activate_and_settle(&mut runner, P0, reanimator, Some(valgavoth));
    let valgavoth = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Valgavoth, Harrower of Souls")
        .expect("Valgavoth returned to the battlefield");
    let hand = runner.state().players[0].hand.len();

    activate_and_settle(&mut runner, P1, drains[1], None);
    assert_eq!(plus_counters(&runner, valgavoth), 0);
    assert_eq!(runner.state().players[0].hand.len(), hand);
}

// ---------------------------------------------------------------------------
// Winter, Cynical Opportunist
// ---------------------------------------------------------------------------

const WINTER_CYNICAL_OPPORTUNIST: &str = "Deathtouch\nWhenever Winter attacks, mill three cards.\nDelirium \u{2014} At the beginning of your end step, you may exile any number of cards from your graveyard with four or more card types among them. If you do, put a permanent card from among them onto the battlefield with a finality counter on it.";

struct WinterBoard {
    runner: GameRunner,
    bear: ObjectId,
    forest: ObjectId,
    shock: ObjectId,
    divination: ObjectId,
}

/// P0 controls Winter with a creature, a land, an instant and a sorcery in
/// their graveyard (four card types), and reaches their end step with Winter's
/// trigger offered.
fn winter_end_step() -> WinterBoard {
    let mut sc = GameScenario::new_n_player(3, 57);
    sc.at_phase(Phase::PostCombatMain);
    sc.add_creature_from_oracle(
        P0,
        "Winter, Cynical Opportunist",
        2,
        5,
        WINTER_CYNICAL_OPPORTUNIST,
    );
    let bear = sc.add_creature_to_graveyard(P0, "Grizzly Bears", 2, 2).id();
    let forest = sc.add_land_to_graveyard(P0, "Forest").id();
    let shock = sc.add_spell_to_graveyard(P0, "Shock", true).id();
    let divination = sc.add_spell_to_graveyard(P0, "Divination", false).id();
    sc.add_creature_to_graveyard(P1, "Hill Giant", 3, 3);
    let mut runner = sc.build();
    runner.advance_to_end_step();
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice { .. } => break,
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept Winter's trigger");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt before Winter's exile: {other:?}"),
        }
    }
    WinterBoard {
        runner,
        bear,
        forest,
        shock,
        divination,
    }
}

/// CR 608.2d + CR 205.2a: the exiled set needs four card types among its
/// cards. Three types are refused; the four-type set is exiled, and the
/// permanent card P0 picks from among them enters with a finality counter.
#[test]
fn winter_exiles_four_card_types_and_returns_a_permanent_with_finality() {
    let WinterBoard {
        mut runner,
        bear,
        forest,
        shock,
        divination,
    } = winter_end_step();
    let WaitingFor::EffectZoneChoice { cards, .. } = runner.state().waiting_for.clone() else {
        panic!("Winter offers the exile choice");
    };
    assert_eq!(cards.len(), 4, "only P0's own graveyard is offered");

    assert!(
        runner
            .act(GameAction::SelectCards {
                cards: vec![bear, forest, shock],
            })
            .is_err(),
        "three card types are not enough"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![bear, forest, shock, divination],
        })
        .expect("four card types among them");
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice { cards, .. } => {
                assert!(cards.contains(&bear) && !cards.contains(&shock));
                runner
                    .act(GameAction::SelectCards { cards: vec![bear] })
                    .expect("Grizzly Bears is a permanent card from among them");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    let state = runner.state();
    assert_eq!(state.objects[&bear].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&bear]
            .counters
            .get(&engine::types::counter::CounterType::Finality)
            .copied(),
        Some(1)
    );
    for card in [forest, shock, divination] {
        assert_eq!(state.objects[&card].zone, Zone::Exile);
    }
}

/// Control: P0 may choose to exile nothing, and then nothing comes back.
#[test]
fn winter_exiling_nothing_returns_nothing() {
    let WinterBoard {
        mut runner,
        bear,
        forest,
        shock,
        divination,
    } = winter_end_step();
    runner
        .act(GameAction::SelectCards { cards: vec![] })
        .expect("choosing no card performs nothing");
    let state = runner.state();
    for card in [bear, forest, shock, divination] {
        assert_eq!(state.objects[&card].zone, Zone::Graveyard);
    }
}

// ---------------------------------------------------------------------------
// Lwaxana Troi, Charming Guest
// ---------------------------------------------------------------------------

const LWAXANA_TROI: &str = "You may choose not to untap Lwaxana Troi during your untap step.\n{2}, {T}: Choose another target creature you control. For as long as Lwaxana Troi remains tapped, if a triggered ability of that creature triggers, that ability triggers an additional time.";
const END_STEP_LIFE: &str = "At the beginning of your end step, you gain 1 life.";

struct LwaxanaBoard {
    runner: GameRunner,
    lwaxana: ObjectId,
    chosen: ObjectId,
}

/// Three players, P0's postcombat main. P0 controls Lwaxana, two lands and two
/// copies of a creature whose end-step trigger gains 1 life; Lwaxana is
/// activated targeting the first copy.
fn lwaxana_board() -> LwaxanaBoard {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PostCombatMain);
    let lwaxana = sc
        .add_creature_from_oracle(P0, "Lwaxana Troi, Charming Guest", 1, 3, LWAXANA_TROI)
        .id();
    let chosen = sc
        .add_creature_from_oracle(P0, "Chosen Acolyte", 1, 1, END_STEP_LIFE)
        .id();
    sc.add_creature_from_oracle(P0, "Other Acolyte", 1, 1, END_STEP_LIFE);
    sc.add_basic_land(P0, engine::types::mana::ManaColor::White);
    sc.add_basic_land(P0, engine::types::mana::ManaColor::White);
    let mut runner = sc.build();
    activate_and_settle(&mut runner, P0, lwaxana, Some(chosen));
    LwaxanaBoard {
        runner,
        lwaxana,
        chosen,
    }
}

/// Settle P0's end step: pass priority until the stack is empty again.
fn settle_end_step(runner: &mut GameRunner) {
    runner.advance_to_end_step();
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => return,
        }
    }
}

/// CR 603.2d: while Lwaxana stays tapped, the chosen creature's end-step
/// trigger triggers an additional time; the other copy triggers once.
#[test]
fn lwaxana_doubles_only_the_chosen_creatures_triggers() {
    let LwaxanaBoard {
        mut runner,
        lwaxana,
        chosen,
    } = lwaxana_board();
    assert!(runner.state().objects[&lwaxana].tapped);
    assert_eq!(runner.state().objects[&chosen].zone, Zone::Battlefield);
    let life = runner.state().players[0].life;
    settle_end_step(&mut runner);
    assert_eq!(
        runner.state().players[0].life,
        life + 3,
        "chosen creature's trigger twice plus the other creature's once"
    );
}

/// Control (CR 611.2b): once Lwaxana untaps, the doubling ends and each
/// creature's trigger triggers once.
#[test]
fn lwaxana_doubling_ends_when_she_untaps() {
    let LwaxanaBoard {
        mut runner,
        lwaxana,
        ..
    } = lwaxana_board();
    runner
        .state_mut()
        .objects
        .get_mut(&lwaxana)
        .expect("Lwaxana")
        .tapped = false;
    let life = runner.state().players[0].life;
    settle_end_step(&mut runner);
    assert_eq!(runner.state().players[0].life, life + 2);
}

// ---------------------------------------------------------------------------
// Mimeoplasm, Revered One
// ---------------------------------------------------------------------------

const MIMEOPLASM: &str = "As Mimeoplasm enters, exile up to X creature cards from your graveyard. It enters with three +1/+1 counters on it for each creature card exiled this way.\n{2}: Mimeoplasm becomes a copy of target creature card exiled with it, except it's 0/0 and has this ability.";

/// CR 707.2 + CR 607.2a: "{2}: becomes a copy of target creature card exiled
/// with it" declares its target among the cards Mimeoplasm exiled (not a card
/// in exile for another reason); Mimeoplasm becomes a 0/0 copy that keeps its
/// counters and this ability, so it can become a copy of another one later.
#[test]
fn mimeoplasm_becomes_a_copy_of_a_card_it_exiled_and_keeps_the_ability() {
    use engine::types::ability::TargetRef;
    use engine::types::game_state::{ExileLink, ExileLinkKind};
    use engine::types::mana::{ManaType, ManaUnit};

    let mut sc = GameScenario::new_n_player(3, 60);
    sc.at_phase(Phase::PreCombatMain);
    let mimeoplasm = sc
        .add_creature_from_oracle(P0, "Mimeoplasm, Revered One", 0, 0, MIMEOPLASM)
        .id();
    let giant = sc.add_creature_to_exile(P0, "Hill Giant", 3, 3).id();
    let bear = sc.add_creature_to_exile(P0, "Grizzly Bears", 2, 2).id();
    let stranger = sc.add_creature_to_exile(P1, "Stranger", 4, 4).id();
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        for exiled_id in [giant, bear] {
            st.exile_links.push(ExileLink {
                exiled_id,
                source_id: mimeoplasm,
                kind: ExileLinkKind::TrackedBySource,
                supplier: None,
            });
        }
        let obj = st.objects.get_mut(&mimeoplasm).expect("Mimeoplasm");
        obj.counters
            .insert(engine::types::counter::CounterType::Plus1Plus1, 6);
    }

    let mut activate = |runner: &mut GameRunner, target: ObjectId| -> Vec<TargetRef> {
        give_priority(runner, P0);
        let pool = &mut runner.state_mut().players[0].mana_pool;
        for _ in 0..2 {
            pool.add(ManaUnit::new(
                ManaType::Colorless,
                ObjectId(0),
                false,
                vec![],
            ));
        }
        runner
            .act(GameAction::ActivateAbility {
                source_id: mimeoplasm,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("{2}: becomes a copy");
        let mut offered = Vec::new();
        for _ in 0..20 {
            match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { selection, .. } => {
                    offered = selection.current_legal_targets.clone();
                    runner
                        .act(GameAction::ChooseTarget {
                            target: Some(TargetRef::Object(target)),
                        })
                        .expect("choose the exiled card");
                }
                WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                    runner.act(GameAction::PassPriority).expect("pass");
                }
                _ => break,
            }
        }
        offered
    };

    let offered = activate(&mut runner, giant);
    assert!(offered.contains(&TargetRef::Object(bear)), "{offered:?}");
    assert!(
        !offered.contains(&TargetRef::Object(stranger)),
        "{offered:?}"
    );
    let obj = &runner.state().objects[&mimeoplasm];
    assert_eq!(obj.name, "Hill Giant");
    assert_eq!((obj.power, obj.toughness), (Some(6), Some(6)));

    // It kept "this ability": it can now become a copy of the other card.
    activate(&mut runner, bear);
    let obj = &runner.state().objects[&mimeoplasm];
    assert_eq!(obj.name, "Grizzly Bears");
    assert_eq!((obj.power, obj.toughness), (Some(6), Some(6)));
}

// ---------------------------------------------------------------------------
// Cosima, God of the Voyage — "If you don't, return Cosima to the battlefield
// with X +1/+1 counters on it and draw X cards, where X is the number of voyage
// counters on it." (CR 107.3i: one X for both instructions, read from the
// exiled Cosima's voyage counters.)
// ---------------------------------------------------------------------------

const COSIMA_GOD_OF_THE_VOYAGE: &str = "At the beginning of your upkeep, you may exile Cosima. If you do, it gains \"Whenever a land you control enters, if Cosima is exiled, you may put a voyage counter on it. If you don't, return Cosima to the battlefield with X +1/+1 counters on it and draw X cards, where X is the number of voyage counters on it.\"";

/// Three players. P0 controls Cosima, exiles it in its upkeep, then plays
/// one land per answer in `answers` during its main phase (each answer is
/// whether to put a voyage counter on Cosima). Returns the runner, the
/// Cosima on the battlefield (if it came back) and the cards drawn by the
/// land triggers.
fn cosima_voyage(answers: &[bool]) -> (GameRunner, Option<ObjectId>, usize) {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::Untap);
    s.add_creature_from_oracle(
        P0,
        "Cosima, God of the Voyage",
        2,
        4,
        COSIMA_GOD_OF_THE_VOYAGE,
    );
    let lands: Vec<ObjectId> = (0..answers.len())
        .map(|n| s.add_land_to_hand(P0, &format!("Voyage Land {n}")).id())
        .collect();
    s.add_land_to_hand(P0, "Spare Land");
    for _ in 0..8 {
        s.add_card_to_library_top(P0, "Library Card");
    }
    let mut runner = s.build();
    runner.advance_to_upkeep();
    settle_answering(&mut runner, &mut std::iter::repeat(true));
    let cosima_in_exile = runner
        .state()
        .objects
        .values()
        .any(|o| o.name == "Cosima, God of the Voyage" && o.zone == Zone::Exile);
    assert!(cosima_in_exile, "Cosima was exiled in the upkeep");
    runner.advance_to_phase(Phase::PreCombatMain);
    // One land more than the answers: the spare one is for the control below.
    runner.state_mut().max_lands_per_turn = u8::try_from(answers.len() + 1).unwrap();

    let mut drawn = 0;
    for (land, answer) in lands.into_iter().zip(answers.iter().copied()) {
        let card_id = runner.state().objects[&land].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: land,
                card_id,
            })
            .expect("play the land");
        let hand = runner.state().players[0].hand.len();
        settle_answering(&mut runner, &mut std::iter::once(answer));
        drawn += runner.state().players[0].hand.len() - hand;
    }
    let returned = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Cosima, God of the Voyage");
    (runner, returned, drawn)
}

/// Settle the stack, answering each optional choice with the next answer.
fn settle_answering(runner: &mut GameRunner, answers: &mut dyn Iterator<Item = bool>) {
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                let accept = answers.next().expect("an answer for the optional choice");
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("answer the optional choice");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => return,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the stack never settled");
}

/// Two voyage counters, then a declined third: Cosima returns with two
/// +1/+1 counters and P0 draws two cards.
#[test]
fn cosima_returns_with_x_counters_and_draws_x_cards() {
    let (runner, returned, drawn) = cosima_voyage(&[true, true, false]);
    let cosima = returned.expect("Cosima returned to the battlefield");
    assert_eq!(plus_counters(&runner, cosima), 2);
    assert_eq!(drawn, 2);
}

/// Control: declining at the first land returns Cosima with no counters
/// and draws nothing.
#[test]
fn cosima_declined_at_once_returns_bare_and_draws_nothing() {
    let (mut runner, returned, drawn) = cosima_voyage(&[false]);
    let cosima = returned.expect("Cosima returned to the battlefield");
    assert_eq!(plus_counters(&runner, cosima), 0);
    assert_eq!(drawn, 0);

    // CR 400.7: the ability was granted to the exiled Cosima. Once it came
    // back it is a new object, so exiling it by other means does not give it
    // the old ability back: a land entering now triggers nothing.
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), cosima, Zone::Exile, &mut events);
    let spare = runner.state().players[0]
        .hand
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Spare Land")
        .expect("the spare land");
    let card_id = runner.state().objects[&spare].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: spare,
            card_id,
        })
        .expect("play the spare land");
    assert!(runner.state().stack.is_empty(), "the old grant is gone");
}

// ---------------------------------------------------------------------------
// Alaundo the Seer
// ---------------------------------------------------------------------------

const ALAUNDO_THE_SEER: &str = "{T}: Draw a card, then exile a card from your hand and put a number of time counters on it equal to its mana value. It gains \"When the last time counter is removed from this card, if it's exiled, you may cast it without paying its mana cost. If you cast a creature spell this way, it gains haste until end of turn.\" Then remove a time counter from each other card you own in exile.";

/// Answer every prompt until the stack is empty: pick the action that names
/// `wanted`, else accept an optional effect, else the first legal action.
fn drive_choosing(runner: &mut GameRunner, wanted: ObjectId) {
    let needle = format!("{wanted:?}");
    for _ in 0..80 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = actions
                    .iter()
                    .find(|action| format!("{action:?}").contains(&needle))
                    .or_else(|| {
                        actions.iter().find(|action| {
                            matches!(action, GameAction::DecideOptionalEffect { accept: true })
                        })
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("a legal action");
                runner.act(pick).expect("answer the prompt");
            }
        }
    }
    panic!("the stack never settled");
}

fn time_counters(runner: &GameRunner, object: ObjectId) -> u32 {
    runner.state().objects[&object]
        .counters
        .get(&engine::types::counter::CounterType::Time)
        .copied()
        .unwrap_or(0)
}

/// CR 611.2a + CR 113.6b + CR 122.1: Alaundo exiles Bear ({G}) with one time
/// counter and Bear gains a trigger that functions in exile. The next
/// activation exiles Elf and removes a counter from each other card P0 owns in
/// exile: Bear's last counter goes, its granted trigger fires and P0 casts it
/// free, with haste. Control: "Old", exiled with one time counter but no
/// granted ability, also loses its last counter and stays in exile.
#[test]
fn alaundo_casts_the_exiled_card_when_its_last_time_counter_is_removed() {
    use engine::types::counter::CounterType;
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new_n_player(3, 57);
    s.at_phase(Phase::PreCombatMain);
    let alaundo = s
        .add_creature_from_oracle(P0, "Alaundo the Seer", 3, 5, ALAUNDO_THE_SEER)
        .id();
    let old = s.add_creature_to_exile(P0, "Old", 1, 1).id();
    s.with_counter(old, CounterType::Time, 1);
    let green = ManaCost::Cost {
        shards: vec![ManaCostShard::Green],
        generic: 0,
    };
    for _ in 0..3 {
        s.add_card_to_library_top(P0, "Filler");
    }
    let elf = s
        .add_creature_to_library_top(P0, "Elf", 1, 1)
        .with_mana_cost(green.clone())
        .id();
    let bear = s
        .add_creature_to_library_top(P0, "Bear", 2, 2)
        .with_mana_cost(green)
        .id();
    let mut runner = s.build();

    let activate = |runner: &mut GameRunner, exiled: ObjectId| {
        runner.state_mut().objects.get_mut(&alaundo).unwrap().tapped = false;
        runner
            .act(GameAction::ActivateAbility {
                source_id: alaundo,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("activate Alaundo");
        drive_choosing(runner, exiled);
    };

    activate(&mut runner, bear);
    assert_eq!(runner.state().objects[&bear].zone, Zone::Exile);
    assert_eq!(time_counters(&runner, bear), 1);
    assert_eq!(runner.state().objects[&old].zone, Zone::Exile);
    assert_eq!(time_counters(&runner, old), 0);

    activate(&mut runner, elf);
    assert_eq!(runner.state().objects[&elf].zone, Zone::Exile);
    assert_eq!(time_counters(&runner, elf), 1);
    let bear_now = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Bear")
        .expect("Bear was cast and resolved");
    assert!(runner.state().objects[&bear_now]
        .keywords
        .contains(&Keyword::Haste));
    assert_eq!(runner.state().objects[&old].zone, Zone::Exile, "control");
}

// ---------------------------------------------------------------------------
// Herigast, Erupting Nullkite
// ---------------------------------------------------------------------------

const HERIGAST_GRANT: &str =
    "Flying\nEach creature spell you cast has emerge. The emerge cost is equal to its mana cost.";

/// P0 has six Forests, "Fodder" ({2}{G}, a creature) on the battlefield and
/// "Big" ({4}{G}{G}, a creature card) in hand; Herigast too when `herigast`.
/// Casts Big, taking the alternative cost when one is offered and sacrificing
/// Fodder. Returns whether emerge was offered, Fodder's zone and how many
/// Forests were tapped.
fn herigast_cast(herigast: bool) -> (bool, Zone, usize) {
    use engine::types::actions::AlternativeCastDecision;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new_n_player(3, 57);
    s.at_phase(Phase::PreCombatMain);
    if herigast {
        s.add_creature_from_oracle(P0, "Herigast, Erupting Nullkite", 6, 6, HERIGAST_GRANT);
    }
    let forests: Vec<ObjectId> = (0..6)
        .map(|_| s.add_basic_land(P0, ManaColor::Green))
        .collect();
    let fodder = s
        .add_creature_from_oracle(P0, "Fodder", 2, 2, "")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 2,
        })
        .id();
    let big = s
        .add_creature_to_hand_from_oracle(P0, "Big", 6, 6, "")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 4,
        })
        .id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&big].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: big,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Big");
    let mut offered = false;
    for _ in 0..10 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => break,
            WaitingFor::AlternativeCastChoice { .. } => {
                offered = true;
                GameAction::ChooseAlternativeCast {
                    choice: AlternativeCastDecision::Alternative,
                }
            }
            WaitingFor::PayCost { .. } => GameAction::SelectCards {
                cards: vec![fodder],
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            other => panic!("unexpected {other:?}"),
        };
        runner.act(action).expect("answer the prompt");
    }
    assert_eq!(
        runner.state().objects[&big].zone,
        Zone::Stack,
        "Big was cast"
    );
    let tapped = forests
        .iter()
        .filter(|id| runner.state().objects[id].tapped)
        .count();
    (offered, runner.state().objects[&fodder].zone, tapped)
}

/// CR 702.119a + CR 601.2f: with Herigast, Big has emerge at its own mana cost
/// {4}{G}{G}; sacrificing Fodder (mana value 3) leaves {1}{G}{G} to pay.
#[test]
fn herigast_gives_creature_spells_emerge_at_their_mana_cost() {
    let (offered, fodder_zone, tapped) = herigast_cast(true);
    assert!(offered, "emerge is offered");
    assert_eq!(fodder_zone, Zone::Graveyard);
    assert_eq!(tapped, 3);
}

/// Control: without Herigast, Big has no emerge and costs all six Forests.
#[test]
fn herigast_absent_creature_spells_have_no_emerge() {
    let (offered, fodder_zone, tapped) = herigast_cast(false);
    assert!(!offered);
    assert_eq!(fodder_zone, Zone::Battlefield);
    assert_eq!(tapped, 6);
}

// ---------------------------------------------------------------------------
// Stabilizer
// ---------------------------------------------------------------------------

/// The activated abilities P0 is offered on `source` right now.
fn offered_activations(runner: &GameRunner, source: ObjectId) -> usize {
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .filter(|action| {
            matches!(action, GameAction::ActivateAbility { source_id, .. } if *source_id == source)
        })
        .count()
}

/// P0 holds "Cycler" (Cycling {2}) and controls "Pumper" ("{1}: +1/+0") and
/// two Islands; P1 controls Stabilizer when `stabilizer`. Returns how many
/// activations Cycler and Pumper are offered.
fn stabilizer_offers(stabilizer: bool) -> (usize, usize) {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new_n_player(3, 57);
    s.at_phase(Phase::PreCombatMain);
    if stabilizer {
        s.add_artifact_from_oracle(P1, "Stabilizer", "Players can't cycle cards.");
    }
    s.add_basic_land(P0, ManaColor::Blue);
    s.add_basic_land(P0, ManaColor::Blue);
    let cycler = s
        .add_creature_to_hand(P0, "Cycler", 2, 2)
        .from_oracle_text_with_keywords(&["Cycling"], "Cycling {2}")
        .id();
    let pumper = s
        .add_creature_from_oracle(
            P0,
            "Pumper",
            1,
            1,
            "{1}: This creature gets +1/+0 until end of turn.",
        )
        .id();
    let runner = s.build();
    (
        offered_activations(&runner, cycler),
        offered_activations(&runner, pumper),
    )
}

/// CR 602.1 + CR 702.29a: with Stabilizer on the battlefield, even under an
/// opponent's control, no player can cycle; other activated abilities stay.
#[test]
fn stabilizer_stops_cycling_but_not_other_activations() {
    let (cycling, pump) = stabilizer_offers(true);
    assert_eq!(cycling, 0, "cycling is not offered");
    assert!(pump > 0, "a non-cycling activation is still offered");
}

/// Control: without Stabilizer, Cycler can be cycled.
#[test]
fn stabilizer_absent_cycling_is_offered() {
    let (cycling, pump) = stabilizer_offers(false);
    assert!(cycling > 0);
    assert!(pump > 0);
}

// ---------------------------------------------------------------------------
// Kaldring, the Rimestaff
// ---------------------------------------------------------------------------

const KALDRING_THE_RIMESTAFF: &str = "{T}: You may play target snow permanent card from your graveyard this turn. If you do, it enters tapped.";

struct KaldringBoard {
    runner: GameRunner,
    kaldring: ObjectId,
    snow_land: ObjectId,
    snow_creature: ObjectId,
    hand_land: ObjectId,
}

/// Three players, P0's precombat main phase. P0 controls Kaldring and two
/// Islands; its graveyard holds a snow land and a snow creature card ({1}{U});
/// its hand holds a plain land.
fn kaldring_board() -> KaldringBoard {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new_n_player(3, 57);
    s.at_phase(Phase::PreCombatMain);
    let kaldring = s
        .add_creature_from_oracle(P0, "Kaldring, the Rimestaff", 3, 2, KALDRING_THE_RIMESTAFF)
        .id();
    s.add_basic_land(P0, ManaColor::Blue);
    s.add_basic_land(P0, ManaColor::Blue);
    let snow_land = s
        .add_land_to_graveyard(P0, "Snow-Covered Island")
        .as_snow()
        .id();
    let snow_creature = s
        .add_creature_to_graveyard(P0, "Rime Walker", 2, 2)
        .as_snow()
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 1,
        })
        .id();
    let hand_land = s.add_land_to_hand(P0, "Plain Land").id();
    KaldringBoard {
        runner: s.build(),
        kaldring,
        snow_land,
        snow_creature,
        hand_land,
    }
}

fn play_land(runner: &mut GameRunner, land: ObjectId) -> Result<(), String> {
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .map(|_| ())
        .map_err(|err| format!("{err:?}"))
}

/// CR 614.1d + CR 305.1: a snow land played through Kaldring's permission
/// enters the battlefield tapped.
#[test]
fn kaldring_land_played_from_graveyard_enters_tapped() {
    let mut b = kaldring_board();
    activate_and_settle(&mut b.runner, P0, b.kaldring, Some(b.snow_land));
    play_land(&mut b.runner, b.snow_land).expect("the snow land can be played");
    let land = &b.runner.state().objects[&b.snow_land];
    assert_eq!(land.zone, Zone::Battlefield);
    assert!(land.tapped, "the land played this way enters tapped");
}

/// CR 614.1d + CR 601.2a: a snow creature cast through Kaldring's permission
/// enters the battlefield tapped.
#[test]
fn kaldring_creature_cast_from_graveyard_enters_tapped() {
    let mut b = kaldring_board();
    activate_and_settle(&mut b.runner, P0, b.kaldring, Some(b.snow_creature));
    give_priority(&mut b.runner, P0);
    let card_id = b.runner.state().objects[&b.snow_creature].card_id;
    b.runner
        .act(GameAction::CastSpell {
            object_id: b.snow_creature,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the snow creature can be cast from the graveyard");
    resolve(&mut b.runner);
    let creature = &b.runner.state().objects[&b.snow_creature];
    assert_eq!(creature.zone, Zone::Battlefield);
    assert!(creature.tapped, "the creature cast this way enters tapped");
}

/// Control: without Kaldring's activation the graveyard land can't be played,
/// and a land played from hand enters untapped.
#[test]
fn kaldring_unused_graveyard_is_closed_and_hand_land_enters_untapped() {
    let mut b = kaldring_board();
    assert!(play_land(&mut b.runner, b.snow_land).is_err());
    play_land(&mut b.runner, b.hand_land).expect("the hand land can be played");
    let land = &b.runner.state().objects[&b.hand_land];
    assert_eq!(land.zone, Zone::Battlefield);
    assert!(!land.tapped);
    assert_eq!(b.runner.state().objects[&b.snow_land].zone, Zone::Graveyard);
}
