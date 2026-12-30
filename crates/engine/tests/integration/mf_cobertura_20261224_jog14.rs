//! Cobertura, faixa A (jog14): engine tests that play each fixed card, with a
//! control case.

use engine::game::combat::AttackTarget;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// "that player chooses an attacking creature. It gets +2/+0" is a choice made
// by the attacking player while the trigger resolves (CR 115.10 + CR 608.2d),
// gated on that player not attacking you, the player (CR 506.2 + CR 506.3):
// Mirkwood Trapper
// ---------------------------------------------------------------------------

const MIRKWOOD_TRAPPER: &str = "Whenever a player attacks you, target attacking creature gets -2/-0 until end of turn.\nWhenever a player attacks, if they aren't attacking you, that player chooses an attacking creature. It gets +2/+0 until end of turn.";

struct Ambush {
    runner: GameRunner,
    two_two: ObjectId,
    three_three: ObjectId,
    planeswalker: ObjectId,
}

/// P1 controls Mirkwood Trapper and a planeswalker; P0, the active player,
/// controls a 2/2 and a 3/3 ready to attack.
fn ambush() -> Ambush {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    scenario.add_creature_from_oracle(P1, "Mirkwood Trapper", 2, 2, MIRKWOOD_TRAPPER);
    let planeswalker = scenario
        .add_planeswalker_from_oracle(P1, "Test Walker", "Jace", 5, "+1: You gain 1 life.")
        .id();
    let two_two = scenario.add_creature(P0, "Two Two", 2, 2).id();
    let three_three = scenario.add_creature(P0, "Three Three", 3, 3).id();
    Ambush {
        runner: scenario.build(),
        two_two,
        three_three,
        planeswalker,
    }
}

/// Declare `attacks`, then resolve every trigger. The attacking player's
/// creature choice picks `pick`; returns who was asked and what was offered.
fn attack(
    a: &mut Ambush,
    attacks: &[(ObjectId, AttackTarget)],
    pick: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    a.runner.advance_to_combat();
    a.runner
        .declare_attackers(attacks)
        .expect("declare attackers");
    let mut asked = None;
    for _ in 0..40 {
        match a.runner.state().waiting_for.clone() {
            WaitingFor::ChooseObjectsSelection {
                player, eligible, ..
            } => {
                let offered = eligible
                    .iter()
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                asked = Some((player, offered));
                a.runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(pick)],
                    })
                    .expect("choose the attacking creature");
            }
            _ => {
                a.runner.advance_until_stack_empty();
                if a.runner.state().stack.is_empty()
                    && !matches!(
                        a.runner.state().waiting_for,
                        WaitingFor::ChooseObjectsSelection { .. }
                    )
                {
                    break;
                }
            }
        }
    }
    evaluate_layers(a.runner.state_mut());
    asked
}

fn power(a: &Ambush, id: ObjectId) -> i32 {
    a.runner.state().objects[&id].power.expect("a creature")
}

#[test]
fn mirkwood_trapper_attacking_only_its_planeswalker_lets_the_attacker_pump_a_chosen_attacker() {
    let mut a = ambush();
    let walker = AttackTarget::Planeswalker(a.planeswalker);
    let (two_two, three_three) = (a.two_two, a.three_three);
    let asked = attack(
        &mut a,
        &[(two_two, walker), (three_three, walker)],
        three_three,
    );

    let (chooser, offered) = asked.expect("the attacking player chooses an attacking creature");
    assert_eq!(chooser, P0, "the attacking player makes the choice");
    assert!(offered.contains(&two_two) && offered.contains(&three_three));
    assert_eq!(power(&a, three_three), 5, "the chosen attacker gets +2/+0");
    assert_eq!(power(&a, two_two), 2, "the other attacker is untouched");
}

#[test]
fn mirkwood_trapper_attacking_its_controller_shrinks_an_attacker_and_grants_no_bonus() {
    let mut a = ambush();
    let two_two = a.two_two;
    let asked = attack(&mut a, &[(two_two, AttackTarget::Player(P1))], two_two);

    assert!(asked.is_none(), "an attack on you grants no choice");
    assert_eq!(power(&a, two_two), 0, "the attacker gets -2/-0");
}

// ---------------------------------------------------------------------------
// "that player chooses a permanent card in your graveyard" after "deals combat
// damage to a player": the damaged player makes the choice from the
// controller's graveyard (CR 603.2 + CR 608.2d): Neyam Shai Murad
// ---------------------------------------------------------------------------

const NEYAM_SHAI_MURAD: &str = "Rogue Trader \u{2014} Whenever Neyam Shai Murad deals combat damage to a player, you may have that player return target permanent card from their graveyard to their hand. If you do, that player chooses a permanent card in your graveyard, then you put it onto the battlefield under your control.";

struct Trade {
    runner: GameRunner,
    neyam: ObjectId,
    their_card: ObjectId,
    my_bear: ObjectId,
    my_ogre: ObjectId,
}

/// P0 attacks with Neyam Shai Murad; P1's graveyard holds a creature card,
/// P0's holds two.
fn trade() -> Trade {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let neyam = scenario
        .add_creature_from_oracle(P0, "Neyam Shai Murad", 3, 3, NEYAM_SHAI_MURAD)
        .id();
    let their_card = scenario
        .add_creature_to_graveyard(P1, "Their Elf", 1, 1)
        .id();
    let my_bear = scenario.add_creature_to_graveyard(P0, "My Bear", 2, 2).id();
    let my_ogre = scenario.add_creature_to_graveyard(P0, "My Ogre", 3, 3).id();
    Trade {
        runner: scenario.build(),
        neyam,
        their_card,
        my_bear,
        my_ogre,
    }
}

/// Attack with Neyam unblocked and resolve its trigger: target `their_card`,
/// answer the "you may" with `accept`, and pick `pick` in the graveyard
/// choice. Returns who made that choice and what it offered.
fn rogue_trade(t: &mut Trade, accept: bool, pick: ObjectId) -> Option<(PlayerId, Vec<ObjectId>)> {
    t.runner.advance_to_combat();
    t.runner
        .declare_attackers(&[(t.neyam, AttackTarget::Player(P1))])
        .expect("declare attackers");
    let mut asked = None;
    for _ in 0..80 {
        let state = t.runner.state();
        let action = match &state.waiting_for {
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(t.their_card)),
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                asked = Some((*player, cards.clone()));
                GameAction::SelectCards { cards: vec![pick] }
            }
            WaitingFor::Priority { .. }
                if state.stack.is_empty() && state.phase == Phase::PostCombatMain =>
            {
                break;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        t.runner.act(action).expect("the action is legal");
    }
    asked
}

#[test]
fn neyam_shai_murad_the_damaged_player_trades_a_card_and_picks_one_of_yours() {
    let mut t = trade();
    let (their_card, my_bear, my_ogre) = (t.their_card, t.my_bear, t.my_ogre);
    let asked = rogue_trade(&mut t, true, my_bear);

    let (chooser, offered) = asked.expect("a permanent card is chosen in your graveyard");
    assert_eq!(chooser, P1, "the damaged player makes the choice");
    assert!(offered.contains(&my_bear) && offered.contains(&my_ogre));
    assert!(
        !offered.contains(&their_card),
        "the choice is in your graveyard"
    );
    assert_eq!(
        t.runner.state().objects[&their_card].zone,
        Zone::Hand,
        "their card returns to hand"
    );
    assert_eq!(
        t.runner.state().objects[&my_bear].zone,
        Zone::Battlefield,
        "the chosen card enters"
    );
    assert_eq!(t.runner.state().objects[&my_bear].controller, P0);
    assert_eq!(
        t.runner.state().objects[&my_ogre].zone,
        Zone::Graveyard,
        "the other card stays"
    );
}

#[test]
fn neyam_shai_murad_declining_moves_nothing() {
    let mut t = trade();
    let (their_card, my_bear, my_ogre) = (t.their_card, t.my_bear, t.my_ogre);
    let asked = rogue_trade(&mut t, false, my_bear);

    assert!(asked.is_none(), "no card is chosen when you decline");
    assert_eq!(t.runner.state().objects[&their_card].zone, Zone::Graveyard);
    assert_eq!(t.runner.state().objects[&my_bear].zone, Zone::Graveyard);
    assert_eq!(t.runner.state().objects[&my_ogre].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// "where X is the [total] number of creatures those players control" after
// "Choose any number of target players" counts the creatures of every declared
// player target (CR 608.2c + CR 115.1): Officious Interrogation, Call the
// Coppercoats
// ---------------------------------------------------------------------------

const OFFICIOUS_INTERROGATION: &str = "This spell costs {W}{U} more to cast for each target beyond the first.\nChoose any number of target players. Investigate X times, where X is the total number of creatures those players control.";

const CALL_THE_COPPERCOATS: &str = "Strive \u{2014} This spell costs {1}{W} more to cast for each target beyond the first.\nChoose any number of target opponents. Create X 1/1 white Human Soldier creature tokens, where X is the number of creatures those opponents control.";

/// P0 controls one creature and P1 two; P0 casts `text` (printed cost waived,
/// extra-target costs funded) choosing `targets`. Returns the number of tokens
/// with `subtype` P0 then controls.
fn cast_choosing_players(name: &str, text: &str, targets: &[PlayerId], subtype: &str) -> usize {
    use engine::types::mana::{ManaCost, ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, name, true, text)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    scenario.add_creature(P0, "My Bear", 2, 2);
    scenario.add_creature(P1, "Their Bear", 2, 2);
    scenario.add_creature(P1, "Their Ogre", 3, 3);
    let mana = |kind| ManaUnit::new(kind, ObjectId(0), false, vec![]);
    scenario.with_mana_pool(
        P0,
        vec![
            mana(ManaType::White),
            mana(ManaType::Blue),
            mana(ManaType::White),
            mana(ManaType::Colorless),
        ],
    );
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    let mut chosen = Vec::new();
    for _ in 0..80 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => {
                let next = targets.iter().find(|player| !chosen.contains(*player));
                chosen.extend(next);
                GameAction::ChooseTarget {
                    target: next.map(|player| TargetRef::Player(*player)),
                }
            }
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("an action"),
        };
        runner.act(action).expect("the action is legal");
    }
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[*id];
            obj.controller == P0 && obj.card_types.subtypes.iter().any(|s| s == subtype)
        })
        .count()
}

#[test]
fn officious_interrogation_counts_the_creatures_of_every_target_player() {
    let both = cast_choosing_players(
        "Officious Interrogation",
        OFFICIOUS_INTERROGATION,
        &[P0, P1],
        "Clue",
    );
    assert_eq!(both, 3, "one Clue per creature both players control");
}

#[test]
fn officious_interrogation_ignores_creatures_of_players_not_targeted() {
    let one = cast_choosing_players(
        "Officious Interrogation",
        OFFICIOUS_INTERROGATION,
        &[P1],
        "Clue",
    );
    assert_eq!(one, 2, "only the targeted player's creatures count");
}

#[test]
fn call_the_coppercoats_counts_the_creatures_of_the_target_opponents() {
    let tokens = cast_choosing_players(
        "Call the Coppercoats",
        CALL_THE_COPPERCOATS,
        &[P1],
        "Soldier",
    );
    assert_eq!(tokens, 2, "one Soldier per creature the opponent controls");
}

#[test]
fn call_the_coppercoats_with_no_target_creates_nothing() {
    let tokens =
        cast_choosing_players("Call the Coppercoats", CALL_THE_COPPERCOATS, &[], "Soldier");
    assert_eq!(tokens, 0, "no declared opponent, no creature counted");
}

// ---------------------------------------------------------------------------
// CR 701.29a: "fateseal N" — the controller looks at the top N cards of an
// opponent's library (the opponent chosen on resolution) and puts any number on
// the bottom of that library and the rest on top: Spin into Myth, Mesmeric
// Sliver
// ---------------------------------------------------------------------------

const SPIN_INTO_MYTH: &str =
    "Put target creature on top of its owner's library, then fateseal 2. (To fateseal 2, look at the top two cards of an opponent's library, then put any number of them on the bottom of that player's library and the rest on top in any order.)";

const MESMERIC_SLIVER: &str = "All Slivers have \"When this permanent enters, you may fateseal 1.\" (To fateseal 1, its controller looks at the top card of an opponent's library, then they may put that card on the bottom of that library.)";

fn free_cost() -> engine::types::mana::ManaCost {
    engine::types::mana::ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Answers every prompt until the stack is empty. An optional "may" is
/// answered with `accept`; the fateseal arrangement is answered by `arrange`
/// with the offered (holder, cards). Returns the arrangements that were offered.
fn play_out(
    runner: &mut GameRunner,
    accept: bool,
    arrange: impl Fn(PlayerId, &[ObjectId]) -> (Vec<ObjectId>, Vec<ObjectId>),
) -> OfferedArrangements {
    use engine::types::actions::LibraryTopArrangement;
    let mut offered = Vec::new();
    for _ in 0..80 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::LibraryTopArrangement { chooser, sets } => {
                let arrangements = sets
                    .iter()
                    .map(|set| {
                        offered.push((*chooser, set.holder, set.cards.clone()));
                        let (top, bottom) = arrange(set.holder, &set.cards);
                        LibraryTopArrangement {
                            holder: set.holder,
                            top,
                            bottom,
                        }
                    })
                    .collect();
                GameAction::ArrangeLibraryTop { arrangements }
            }
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("an action"),
        };
        runner.act(action).expect("the action is legal");
    }
    offered
}

fn library(runner: &GameRunner, player: PlayerId) -> Vec<ObjectId> {
    runner.state().library_of(player).iter().copied().collect()
}

/// The arrangement prompts seen while resolving: (chooser, holder, cards).
type OfferedArrangements = Vec<(PlayerId, PlayerId, Vec<ObjectId>)>;

/// P0 casts Spin into Myth on P1's creature; `arrange` splits the two looked-at
/// cards. Returns (P1's creature, P1's library before, offered arrangements,
/// P1's library after).
fn spin_into_myth(
    arrange: impl Fn(PlayerId, &[ObjectId]) -> (Vec<ObjectId>, Vec<ObjectId>),
) -> (ObjectId, Vec<ObjectId>, OfferedArrangements, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B", "P0 Top C"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B", "P1 Top C"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Spin into Myth", true, SPIN_INTO_MYTH)
        .with_mana_cost(free_cost())
        .id();
    let ogre = scenario.add_creature(P1, "Their Ogre", 3, 3).id();
    let mut runner = scenario.build();
    let before = library(&runner, P1);
    runner.cast(spell).target_object(ogre).resolve();
    let offered = play_out(&mut runner, true, arrange);
    let after = library(&runner, P1);
    (ogre, before, offered, after)
}

#[test]
fn spin_into_myth_fateseals_the_opponent_and_can_bottom_the_spun_creature() {
    let (ogre, before, offered, after) = spin_into_myth(|_, cards| (Vec::new(), cards.to_vec()));
    assert_eq!(
        offered,
        vec![(P0, P1, vec![ogre, before[0]])],
        "the caster looks at the opponent's top two: the spun creature, then the old top"
    );
    assert_eq!(after.len(), before.len() + 1);
    assert_eq!(&after[after.len() - 2..], &[ogre, before[0]]);
    assert_eq!(after[0], before[1], "the next card becomes the top");
}

#[test]
fn spin_into_myth_keeping_both_on_top_leaves_the_creature_on_top() {
    let (ogre, before, offered, after) = spin_into_myth(|_, cards| (cards.to_vec(), Vec::new()));
    assert_eq!(offered.len(), 1);
    assert_eq!(after[0], ogre);
    assert_eq!(&after[1..], &before[..]);
}

/// P0 controls Mesmeric Sliver or casts it (`cast_mesmeric`), then casts a
/// creature with `subtype`; every "may" is answered with `accept` and the
/// looked-at card goes to the bottom. Returns the offered arrangements and
/// P1's library before and after.
fn mesmeric_sliver(
    cast_mesmeric: bool,
    subtype: Option<&str>,
    accept: bool,
) -> (OfferedArrangements, Vec<ObjectId>, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B", "P0 Top C"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B", "P1 Top C"]);
    let mesmeric = if cast_mesmeric {
        scenario
            .add_creature_to_hand_from_oracle(P0, "Mesmeric Sliver", 2, 2, MESMERIC_SLIVER)
            .with_subtypes(vec!["Sliver"])
            .with_mana_cost(free_cost())
            .id()
    } else {
        scenario
            .add_creature_from_oracle(P0, "Mesmeric Sliver", 2, 2, MESMERIC_SLIVER)
            .with_subtypes(vec!["Sliver"])
            .id()
    };
    let other = subtype.map(|subtype| {
        scenario
            .add_creature_to_hand(P0, "Newcomer", 1, 1)
            .with_subtypes(vec![subtype])
            .with_mana_cost(free_cost())
            .id()
    });
    let mut runner = scenario.build();
    let before = library(&runner, P1);
    let to_bottom = |_: PlayerId, cards: &[ObjectId]| (Vec::new(), cards.to_vec());
    let mut offered = Vec::new();
    for spell in [cast_mesmeric.then_some(mesmeric), other]
        .into_iter()
        .flatten()
    {
        // A plain cast, so every prompt (the trigger's "may" included) is
        // answered here rather than by the scenario helper's defaults.
        let card_id = runner.state().objects[&spell].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: Vec::new(),
                payment_mode: Default::default(),
            })
            .expect("the creature is cast");
        offered.extend(play_out(&mut runner, accept, to_bottom));
    }
    let after = library(&runner, P1);
    (offered, before, after)
}

#[test]
fn mesmeric_sliver_entering_lets_its_controller_bottom_the_opponents_top_card() {
    let (offered, before, after) = mesmeric_sliver(true, None, true);
    assert_eq!(offered, vec![(P0, P1, vec![before[0]])]);
    assert_eq!(after[0], before[1]);
    assert_eq!(*after.last().unwrap(), before[0]);
}

#[test]
fn mesmeric_sliver_declining_the_fateseal_leaves_the_library_alone() {
    let (offered, before, after) = mesmeric_sliver(true, None, false);
    assert!(offered.is_empty());
    assert_eq!(after, before);
}

#[test]
fn mesmeric_sliver_grants_the_fateseal_to_another_sliver_entering() {
    let (offered, before, after) = mesmeric_sliver(false, Some("Sliver"), true);
    assert_eq!(offered, vec![(P0, P1, vec![before[0]])]);
    assert_eq!(*after.last().unwrap(), before[0]);
}

#[test]
fn mesmeric_sliver_grants_nothing_to_a_creature_that_is_not_a_sliver() {
    let (offered, before, after) = mesmeric_sliver(false, Some("Bear"), true);
    assert!(offered.is_empty());
    assert_eq!(after, before);
}
