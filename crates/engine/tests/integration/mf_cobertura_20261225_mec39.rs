//! Faixa C cobertura (mec39): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityCost, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, PayCostKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn pool(types: &[ManaType]) -> Vec<ManaUnit> {
    types
        .iter()
        .map(|t| ManaUnit::new(*t, ObjectId(0), false, vec![]))
        .collect()
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
}

// ---------------------------------------------------------------------------
// Tectonic Split
// ---------------------------------------------------------------------------

const TECTONIC_SPLIT: &str = "As an additional cost to cast this spell, sacrifice half the lands you control, rounded up.\nHexproof\nLands you control have \"{T}: Add three mana of any one color.\"";

/// Tectonic Split in hand, `lands` Forests on the battlefield and {4}{G}{G}
/// floating, so the lands are only the sacrifice.
fn tectonic_split_board(lands: usize) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let forests = (0..lands)
        .map(|_| sc.add_basic_land(P0, ManaColor::Green))
        .collect::<Vec<_>>();
    let mut builder = sc.add_creature_to_hand(P0, "Tectonic Split", 0, 0);
    builder
        .as_enchantment()
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 4,
        })
        .from_oracle_text_with_keywords(&["Hexproof"], TECTONIC_SPLIT);
    let split = builder.id();
    sc.with_mana_pool(P0, pool(&[ManaType::Green; 6]));
    (sc.build(), split, forests)
}

fn lands_on_battlefield(runner: &GameRunner, lands: &[ObjectId]) -> usize {
    lands
        .iter()
        .filter(|id| runner.state().objects[id].zone == Zone::Battlefield)
        .count()
}

/// CR 601.2f + CR 601.2h + CR 701.21a: with five lands, half rounded up is
/// three; the caster chooses which three to sacrifice, and the remaining two
/// get "{T}: Add three mana of any one color."
#[test]
fn tectonic_split_sacrifices_half_the_lands_rounded_up() {
    let (mut runner, split, forests) = tectonic_split_board(5);
    cast(&mut runner, split);
    let WaitingFor::PayCost {
        kind: PayCostKind::Sacrifice,
        choices,
        count,
        min_count,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "the additional cost asks which lands to sacrifice: {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!((count, min_count), (3, 3), "half of five, rounded up");
    assert_eq!(choices.len(), 5, "any of the five lands may be chosen");
    let sacrificed = vec![forests[0], forests[2], forests[4]];
    runner
        .act(GameAction::SelectCards {
            cards: sacrificed.clone(),
        })
        .expect("three lands pay the cost");
    for land in &sacrificed {
        assert_eq!(runner.state().objects[land].zone, Zone::Graveyard);
    }
    assert_eq!(lands_on_battlefield(&runner, &forests), 2);

    runner.resolve_top();
    assert_eq!(runner.state().objects[&split].zone, Zone::Battlefield);
    let kept = forests[1];
    let abilities = &runner.state().objects[&kept].abilities;
    assert!(
        abilities
            .iter()
            .any(|ability| format!("{ability:?}").contains("AnyOneColor")),
        "a remaining land gains the three-mana ability: {abilities:?}"
    );
}

/// Control: two fewer lands still round up — one land means one sacrifice,
/// and with no land the cost is zero, so the spell is cast with nothing
/// sacrificed.
#[test]
fn tectonic_split_with_one_land_or_none() {
    let (mut runner, split, forests) = tectonic_split_board(1);
    cast(&mut runner, split);
    let WaitingFor::PayCost { count, .. } = runner.state().waiting_for.clone() else {
        panic!("one land still pays: {:?}", runner.state().waiting_for);
    };
    assert_eq!(count, 1, "half of one, rounded up");
    runner
        .act(GameAction::SelectCards {
            cards: vec![forests[0]],
        })
        .expect("the only land pays the cost");
    assert_eq!(runner.state().objects[&forests[0]].zone, Zone::Graveyard);

    let (mut runner, split, _) = tectonic_split_board(0);
    cast(&mut runner, split);
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        "no land: nothing to sacrifice, the spell is cast: {:?}",
        runner.state().waiting_for
    );
    runner.resolve_top();
    assert_eq!(runner.state().objects[&split].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Archfiend of Spite
// ---------------------------------------------------------------------------

const ARCHFIEND_OF_SPITE: &str = "Flying\nWhenever a source an opponent controls deals damage to this creature, that source's controller loses that much life unless they sacrifice that many permanents of their choice.\nMadness {3}{B}{B} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)";
const SHOCK: &str = "Shock deals 2 damage to any target.";

/// P0's Archfiend of Spite, `caster`'s Shock in hand with {R} floating and
/// priority on `caster`'s turn, and three vanilla permanents for P1.
fn archfiend_board(caster: PlayerId) -> (GameRunner, ObjectId, ObjectId, Vec<ObjectId>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let archfiend = sc
        .add_creature(P0, "Archfiend of Spite", 5, 6)
        .from_oracle_text_with_keywords(&["Flying", "Madness"], ARCHFIEND_OF_SPITE)
        .id();
    let fodder = (0..3).map(|_| sc.add_vanilla(P1, 1, 1)).collect::<Vec<_>>();
    let shock = sc
        .add_spell_to_hand_from_oracle(caster, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(caster, pool(&[ManaType::Red]));
    let mut runner = sc.build();
    runner.state_mut().active_player = caster;
    runner.state_mut().priority_player = caster;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: caster };
    (runner, archfiend, shock, fodder)
}

/// Casts Shock at the Archfiend and resolves it, leaving whatever the
/// resolution raised.
fn shock_the_archfiend(runner: &mut GameRunner, shock: ObjectId, archfiend: ObjectId) {
    cast(runner, shock);
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(archfiend)],
            })
            .expect("the Archfiend is a legal target");
    }
    for _ in 0..4 {
        if runner.state().objects[&shock].zone != Zone::Stack {
            break;
        }
        runner.pass_holding_team().expect("priority passes");
    }
    assert_eq!(runner.state().objects[&shock].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&archfiend].damage_marked, 2);
}

/// Resolves the Archfiend trigger up to its unless payment, which the source's
/// controller (P1) decides.
fn trigger_to_unless_payment(runner: &mut GameRunner) {
    assert_eq!(runner.state().stack.len(), 1, "the Archfiend trigger waits");
    runner.resolve_top();
    let WaitingFor::UnlessPayment { player, cost, .. } = runner.state().waiting_for.clone() else {
        panic!(
            "the source's controller decides the unless cost: {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(
        player, P1,
        "that source's controller pays, not the Archfiend's"
    );
    assert!(matches!(cost, AbilityCost::Sacrifice(_)), "{cost:?}");
}

/// CR 120.3 + CR 603.2 + CR 118.12a + CR 701.21a: Shock from P1 deals 2 to
/// the Archfiend; P1 sacrifices that many (two) permanents of their choice and
/// loses no life.
#[test]
fn archfiend_of_spite_opponent_pays_by_sacrificing_that_many() {
    let (mut runner, archfiend, shock, fodder) = archfiend_board(P1);
    shock_the_archfiend(&mut runner, shock, archfiend);
    trigger_to_unless_payment(&mut runner);
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("P1 chooses to pay");
    let WaitingFor::WardSacrificeChoice {
        player,
        permanents,
        remaining,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "P1 chooses what to sacrifice: {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(
        (player, remaining),
        (P1, 2),
        "that many: the 2 damage dealt"
    );
    assert!(fodder.iter().all(|id| permanents.contains(id)));
    assert!(!permanents.contains(&archfiend), "only P1's permanents");
    for (picked, id) in [fodder[0], fodder[2]].into_iter().enumerate() {
        if picked == 1 {
            assert!(
                matches!(
                    runner.state().waiting_for,
                    WaitingFor::WardSacrificeChoice { remaining: 1, .. }
                ),
                "one paid, one still owed: {:?}",
                runner.state().waiting_for
            );
            assert_eq!(runner.state().players[1].life, 20, "not yet resolved");
        }
        runner
            .act(GameAction::SelectCards { cards: vec![id] })
            .expect("a permanent pays part of the cost");
    }
    assert_eq!(runner.state().objects[&fodder[0]].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&fodder[2]].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&fodder[1]].zone, Zone::Battlefield);
    assert_eq!(runner.state().players[1].life, 20, "paid: no life lost");
    assert_eq!(runner.state().players[0].life, 20);
}

/// CR 118.12a: declining the sacrifice, P1 loses that much (2) life; and
/// control: P0's own Shock on the Archfiend triggers nothing, since the source
/// isn't an opponent's.
#[test]
fn archfiend_of_spite_declined_costs_life_and_own_source_does_not_trigger() {
    let (mut runner, archfiend, shock, fodder) = archfiend_board(P1);
    shock_the_archfiend(&mut runner, shock, archfiend);
    trigger_to_unless_payment(&mut runner);
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("P1 declines");
    assert_eq!(runner.state().players[1].life, 18, "that much life: 2");
    assert_eq!(runner.state().players[0].life, 20);
    assert!(fodder
        .iter()
        .all(|id| runner.state().objects[id].zone == Zone::Battlefield));

    let (mut runner, archfiend, shock, _) = archfiend_board(P0);
    shock_the_archfiend(&mut runner, shock, archfiend);
    assert!(
        runner.state().stack.is_empty(),
        "P0's own source doesn't trigger the Archfiend: {:?}",
        runner.state().stack
    );
    assert_eq!(runner.state().players[1].life, 20);
    assert_eq!(runner.state().players[0].life, 20);
}

// ---------------------------------------------------------------------------
// Joint Assault
// ---------------------------------------------------------------------------

const JOINT_ASSAULT: &str = "Target creature gets +2/+2 until end of turn. If it's paired with a creature, that creature also gets +2/+2 until end of turn.";

/// Three 2/2s under P0: `soulbonded` and `partner` paired with each other
/// (CR 702.95b), `loner` unpaired. Casts Joint Assault on `victim` and returns
/// each creature's resulting power and toughness.
fn joint_assault_on(pick: usize) -> [(i32, i32); 3] {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let soulbonded = sc.add_creature(P0, "Soulbonded", 2, 2).id();
    let partner = sc.add_creature(P0, "Partner", 2, 2).id();
    let loner = sc.add_creature(P0, "Loner", 2, 2).id();
    let assault = sc
        .add_spell_to_hand_from_oracle(P0, "Joint Assault", true, JOINT_ASSAULT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P0, pool(&[ManaType::Green]));
    let mut runner = sc.build();
    engine::game::pairing::pair_objects(runner.state_mut(), soulbonded, partner, P0);
    let creatures = [soulbonded, partner, loner];
    let victim = creatures[pick];
    cast(&mut runner, assault);
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(victim)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt while casting Joint Assault: {other:?}"),
        };
        runner.act(action).expect("the action is accepted");
    }
    assert_eq!(
        runner.state().objects[&assault].zone,
        Zone::Graveyard,
        "Joint Assault resolved"
    );
    creatures.map(|id| {
        let obj = &runner.state().objects[&id];
        (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0))
    })
}

/// CR 702.95b + CR 611.2a: the target is paired, so "that creature" — the
/// creature it's paired with — also gets +2/+2; the unpaired bystander does
/// not. The partner is not a target of the spell.
#[test]
fn joint_assault_pumps_the_target_and_the_creature_it_is_paired_with() {
    assert_eq!(joint_assault_on(0), [(4, 4), (4, 4), (2, 2)]);
}

/// Control: an unpaired target names no partner, so only it gets +2/+2.
#[test]
fn joint_assault_on_an_unpaired_creature_pumps_only_the_target() {
    assert_eq!(joint_assault_on(2), [(2, 2), (2, 2), (4, 4)]);
}

// ---------------------------------------------------------------------------
// Blood of the Martyr
// ---------------------------------------------------------------------------

const BLOOD_OF_THE_MARTYR: &str = "Until end of turn, if damage would be dealt to any creature, you may have that damage dealt to you instead.";

const SCORCH: &str = "~ deals 3 damage to target creature.";

/// P0 resolves Blood of the Martyr, then casts a 3-damage spell at its own
/// 5/5. `accept` answers each redirect offer. Returns P0's life and the
/// damage marked on the creature.
fn blood_of_the_martyr_then_scorch(accept: bool) -> (i32, u32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let bear = sc.add_creature(P0, "Sturdy Bear", 5, 5).id();
    let martyr = sc
        .add_spell_to_hand_from_oracle(P0, "Blood of the Martyr", true, BLOOD_OF_THE_MARTYR)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 0,
        })
        .id();
    let scorch = sc
        .add_spell_to_hand_from_oracle(P0, "Scorch", true, SCORCH)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P0, pool(&[ManaType::White, ManaType::Red]));
    let mut runner = sc.build();
    let mut offers = 0;
    for spell in [martyr, scorch] {
        cast(&mut runner, spell);
        for _ in 0..40 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(bear)),
                },
                WaitingFor::ReplacementChoice {
                    player, candidates, ..
                } => {
                    // CR 109.5: "you" is the controller of Blood of the Martyr.
                    assert_eq!(player, P0, "the redirect is offered to the caster");
                    let labels: Vec<&str> =
                        candidates.iter().map(|c| c.description.as_str()).collect();
                    assert_eq!(labels, vec!["Accept", "Decline"]);
                    offers += 1;
                    GameAction::ChooseReplacement {
                        index: if accept { 0 } else { 1 },
                    }
                }
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => panic!("unexpected prompt: {other:?}"),
            };
            runner.act(action).expect("the action is accepted");
        }
    }
    assert_eq!(offers, 1, "one damage event, one redirect offer");
    (
        runner.state().players[0].life,
        runner.state().objects[&bear].damage_marked,
    )
}

/// CR 614.1a + CR 614.9: accepting the offer moves all 3 damage from the
/// creature to its controller.
#[test]
fn blood_of_the_martyr_moves_damage_from_a_creature_to_you() {
    assert_eq!(blood_of_the_martyr_then_scorch(true), (17, 0));
}

/// Control: declining leaves the damage on the creature.
#[test]
fn blood_of_the_martyr_declined_leaves_the_damage_on_the_creature() {
    assert_eq!(blood_of_the_martyr_then_scorch(false), (20, 3));
}

// ---------------------------------------------------------------------------
// Flames of the Blood Hand
// ---------------------------------------------------------------------------

const FLAMES_OF_THE_BLOOD_HAND: &str = "Flames of the Blood Hand deals 4 damage to target player or planeswalker. The damage can't be prevented. If that player or that planeswalker's controller would gain life this turn, that player gains no life instead.";

const SOOTHE: &str = "Target player gains 3 life.";

/// P0 casts Flames of the Blood Hand at `flames_target`, then two "Target
/// player gains 3 life." spells, one at each player. Returns both life totals
/// and the planeswalker's loyalty.
fn flames_then_heal_both(at_planeswalker: bool) -> (i32, i32, u32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let walker = sc
        .add_planeswalker_from_oracle(P1, "Opposing Walker", "Gideon", 6, "")
        .id();
    let flames = sc
        .add_spell_to_hand_from_oracle(
            P0,
            "Flames of the Blood Hand",
            true,
            FLAMES_OF_THE_BLOOD_HAND,
        )
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let heals: Vec<ObjectId> = (0..2)
        .map(|_| {
            sc.add_spell_to_hand_from_oracle(P0, "Soothe", true, SOOTHE)
                .with_mana_cost(ManaCost::Cost {
                    shards: vec![ManaCostShard::White],
                    generic: 0,
                })
                .id()
        })
        .collect();
    sc.with_mana_pool(P0, pool(&[ManaType::Red, ManaType::White, ManaType::White]));
    let mut runner = sc.build();
    let flames_target = if at_planeswalker {
        TargetRef::Object(walker)
    } else {
        TargetRef::Player(P1)
    };
    let plan = [
        (flames, flames_target),
        (heals[0], TargetRef::Player(P1)),
        (heals[1], TargetRef::Player(P0)),
    ];
    for (spell, target) in plan {
        cast(&mut runner, spell);
        for _ in 0..40 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(target.clone()),
                },
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => panic!("unexpected prompt: {other:?}"),
            };
            runner.act(action).expect("the action is accepted");
        }
    }
    (
        runner.state().players[0].life,
        runner.state().players[1].life,
        runner.state().objects[&walker].loyalty.unwrap_or(0),
    )
}

/// CR 119.10 + CR 614.1a: the targeted player takes 4 and then gains no life
/// this turn; the caster's own life gain is untouched.
#[test]
fn flames_of_the_blood_hand_stops_the_target_players_life_gain() {
    assert_eq!(flames_then_heal_both(false), (23, 16, 6));
}

/// CR 109.4: aimed at a planeswalker, the 4 damage removes loyalty and the
/// planeswalker's controller is the player who gains no life.
#[test]
fn flames_of_the_blood_hand_at_a_planeswalker_stops_its_controllers_life_gain() {
    assert_eq!(flames_then_heal_both(true), (23, 20, 2));
}

// ---------------------------------------------------------------------------
// Island Sanctuary
// ---------------------------------------------------------------------------

const ISLAND_SANCTUARY: &str = "If you would draw a card during your draw step, instead you may skip that draw. If you do, until your next turn, you can't be attacked except by creatures with flying and/or islandwalk.";

/// What P1's declare-attackers step offers and accepts after P0's draw step
/// with Island Sanctuary, where P0 skips the draw (`skip`) or takes it.
struct SanctuaryOutcome {
    offers: usize,
    cards_drawn: usize,
    /// P1's creatures the prompt lets attack P0, in [bear, bird, walker] order.
    may_attack_p0: [bool; 3],
    /// Whether a declaration of the ground creature attacking P0 is accepted.
    bear_attack_accepted: bool,
}

fn island_sanctuary_through_the_next_attack(skip: bool) -> SanctuaryOutcome {
    use engine::game::combat::AttackTarget;
    use engine::types::keywords::Keyword;

    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Upkeep);
    sc.add_enchantment_from_oracle(P0, "Island Sanctuary", ISLAND_SANCTUARY);
    for i in 0..5 {
        sc.add_card_to_library_top(P0, &format!("P0 Card {i}"));
        sc.add_card_to_library_top(P1, &format!("P1 Card {i}"));
    }
    let bear = sc.add_creature(P1, "Ground Bear", 2, 2).id();
    let bird = sc.add_creature(P1, "Sky Bird", 1, 1).flying().id();
    let walker = sc
        .add_creature(P1, "Island Wader", 1, 1)
        .with_keyword(Keyword::Landwalk("Island".to_string()))
        .id();
    let mut runner = sc.build();
    let hand_before = runner.state().players[0].hand.len();
    let mut offers = 0;
    for _ in 0..300 {
        let state = runner.state();
        if state.active_player == P1
            && matches!(state.waiting_for, WaitingFor::DeclareAttackers { .. })
        {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::ReplacementChoice {
                player, candidates, ..
            } => {
                // CR 614.1a: "you would draw" — only the controller's own draw.
                assert_eq!(player, P0, "the skip is offered to the controller");
                let labels: Vec<&str> = candidates.iter().map(|c| c.description.as_str()).collect();
                assert_eq!(labels, vec!["Accept", "Decline"]);
                offers += 1;
                GameAction::ChooseReplacement {
                    index: if skip { 0 } else { 1 },
                }
            }
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("the action is accepted");
    }
    let WaitingFor::DeclareAttackers {
        valid_attack_targets_by_attacker: Some(targets),
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected P1's declare-attackers prompt, got {:?}",
            runner.state().waiting_for
        );
    };
    let cards_drawn = runner.state().players[0].hand.len() - hand_before;
    let may_attack_p0 = [bear, bird, walker].map(|creature| {
        targets
            .get(&creature)
            .is_some_and(|list| list.contains(&AttackTarget::Player(P0)))
    });
    let bear_attack_accepted = runner
        .declare_attackers(&[(bear, AttackTarget::Player(P0))])
        .is_ok();
    SanctuaryOutcome {
        offers,
        cards_drawn,
        may_attack_p0,
        bear_attack_accepted,
    }
}

/// CR 614.1a + CR 614.6 + CR 508.1c: skipping the draw-step draw means only
/// creatures with flying or islandwalk may attack P0 on the opponent's turn.
#[test]
fn island_sanctuary_skip_keeps_ground_creatures_from_attacking_you() {
    let outcome = island_sanctuary_through_the_next_attack(true);
    assert_eq!(outcome.offers, 1, "one draw-step draw, one offer");
    assert_eq!(outcome.cards_drawn, 0, "the draw was skipped");
    assert_eq!(outcome.may_attack_p0, [false, true, true]);
    assert!(
        !outcome.bear_attack_accepted,
        "a creature without flying or islandwalk can't attack P0"
    );
}

/// CR 614.6: declining draws the card, and nothing restricts the attack.
#[test]
fn island_sanctuary_declined_draws_and_leaves_attacks_open() {
    let outcome = island_sanctuary_through_the_next_attack(false);
    assert_eq!(outcome.offers, 1);
    assert_eq!(outcome.cards_drawn, 1, "the draw happened");
    assert_eq!(outcome.may_attack_p0, [true, true, true]);
    assert!(outcome.bear_attack_accepted);
}

// ---------------------------------------------------------------------------
// Melira, the Living Cure
// ---------------------------------------------------------------------------

const MELIRA: &str = "If you would get one or more poison counters, instead you get one poison counter and you can't get additional poison counters this turn.\nExile Melira: Choose another target creature or artifact. When it's put into a graveyard this turn, return that card to the battlefield under its owner's control.";
const SEEPING_TOXIN: &str = "Target player gets two poison counters.";

/// P1 casts two "target player gets two poison counters" spells at `victim`
/// while P0 controls Melira; when the cap and its lockout both apply, P0
/// applies the one at `first` (CR 616.1). Returns each player's poison
/// counters and the order prompts P0 answered.
fn melira_against_two_poison_spells(victim: PlayerId, first: usize) -> (u32, u32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Melira, the Living Cure", 3, 3)
        .from_oracle_text(MELIRA);
    let toxins: Vec<ObjectId> = (0..2)
        .map(|_| {
            sc.add_spell_to_hand_from_oracle(P1, "Seeping Toxin", true, SEEPING_TOXIN)
                .with_mana_cost(ManaCost::Cost {
                    shards: vec![ManaCostShard::Black],
                    generic: 0,
                })
                .id()
        })
        .collect();
    sc.with_mana_pool(P1, pool(&[ManaType::Black, ManaType::Black]));
    let mut runner = sc.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let mut orders = 0;
    for toxin in toxins {
        cast(&mut runner, toxin);
        for _ in 0..40 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(victim)),
                },
                WaitingFor::ReplacementChoice {
                    player, candidates, ..
                } => {
                    // CR 616.1: the affected player orders the cap and the
                    // lockout, each offered by its own text.
                    assert_eq!(player, P0);
                    let labels: Vec<&str> =
                        candidates.iter().map(|c| c.description.as_str()).collect();
                    assert_eq!(labels.len(), 2);
                    assert!(labels.contains(&"You can't get additional poison counters this turn."));
                    orders += 1;
                    GameAction::ChooseReplacement { index: first }
                }
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => panic!("unexpected prompt: {other:?}"),
            };
            runner.act(action).expect("the action is accepted");
        }
    }
    (
        runner.state().players[0].poison_counters,
        runner.state().players[1].poison_counters,
        orders,
    )
}

/// CR 614.1a + CR 614.17 + CR 616.1: the first placement on Melira's
/// controller becomes one counter; the second meets the cap and the lockout,
/// and in either order it gives no counter this turn.
#[test]
fn melira_turns_poison_into_one_counter_and_locks_out_the_rest_of_the_turn() {
    assert_eq!(melira_against_two_poison_spells(P0, 0), (1, 0, 1));
    assert_eq!(melira_against_two_poison_spells(P0, 1), (1, 0, 1));
}

/// CR 614.1a: "you" is Melira's controller — an opponent gets every counter.
#[test]
fn melira_leaves_an_opponents_poison_counters_alone() {
    assert_eq!(melira_against_two_poison_spells(P1, 0), (0, 4, 0));
}

const MURDER: &str = "Destroy target creature.";

/// Melira's exile ability on P0's bear (`protect`), then a removal spell at
/// the bear. Returns the bear card's zone and Melira's zone.
fn melira_protects_then_bear_destroyed(protect: bool) -> (Zone, Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let melira = sc
        .add_creature(P0, "Melira, the Living Cure", 3, 3)
        .from_oracle_text(MELIRA)
        .id();
    let bear = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, MURDER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P0, pool(&[ManaType::Black]));
    let mut runner = sc.build();
    let mut drive = |runner: &mut GameRunner| {
        for _ in 0..40 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(bear)),
                },
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => panic!("unexpected prompt: {other:?}"),
            };
            runner.act(action).expect("the action is accepted");
        }
    };
    if protect {
        runner
            .act(GameAction::ActivateAbility {
                source_id: melira,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("Melira's ability is activated");
        drive(&mut runner);
    }
    cast(&mut runner, murder);
    drive(&mut runner);
    (
        runner.state().objects[&bear].zone,
        runner.state().objects[&melira].zone,
    )
}

/// CR 603.7c + CR 700.4: exiling Melira sets a delayed trigger; the chosen
/// creature put into the graveyard this turn returns to the battlefield.
#[test]
fn melira_exiled_returns_the_chosen_creature_when_it_dies() {
    assert_eq!(
        melira_protects_then_bear_destroyed(true),
        (Zone::Battlefield, Zone::Exile)
    );
}

/// Control: without the activation the destroyed creature stays in the
/// graveyard.
#[test]
fn melira_unused_leaves_the_destroyed_creature_in_the_graveyard() {
    assert_eq!(
        melira_protects_then_bear_destroyed(false),
        (Zone::Graveyard, Zone::Battlefield)
    );
}
