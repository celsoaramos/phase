//! Cobertura, faixa A (jog11): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::EffectKind;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

/// How many effects of `kind` resolved among `events`.
fn resolved(events: &[GameEvent], kind: EffectKind) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, GameEvent::EffectResolved { kind: found, .. } if *found == kind))
        .count()
}

// ---------------------------------------------------------------------------
// "deals N damage to target player [or planeswalker] and each creature that
// player [or that planeswalker's controller] controls" is ONE damage event
// (CR 120.3 + CR 608.2c): Chandra, Bold Pyromancer; Flame Wave
// ---------------------------------------------------------------------------

const CHANDRA_BOLD_PYROMANCER: &str = "+1: Add {R}{R}. Chandra deals 2 damage to target player.\n\u{2212}3: Chandra deals 3 damage to target creature or planeswalker.\n\u{2212}7: Chandra deals 10 damage to target player and each creature and planeswalker they control.";

/// P0 activates Chandra's −7 at `victim`. Each player controls a 4/4 and a
/// planeswalker with 12 loyalty. Returns (P0 life, P1 life, P0's 4/4 alive,
/// P1's 4/4 alive, P0's walker loyalty, P1's walker loyalty, DamageAll
/// resolutions, DealDamage resolutions).
fn chandra_ultimate(
    victim: PlayerId,
) -> (i32, i32, bool, bool, Option<u32>, Option<u32>, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let chandra = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Chandra, Bold Pyromancer",
            "Chandra",
            8,
            CHANDRA_BOLD_PYROMANCER,
        )
        .id();
    let mine = scenario.add_creature(P0, "Mine", 4, 4).id();
    let theirs = scenario.add_creature(P1, "Theirs", 4, 4).id();
    let my_walker = scenario
        .add_planeswalker_from_oracle(P0, "My Walker", "Test", 12, "+1: You gain 1 life.")
        .id();
    let their_walker = scenario
        .add_planeswalker_from_oracle(P1, "Their Walker", "Test", 12, "+1: You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    let ultimate = runner.state().objects[&chandra]
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, a)| matches!(a.kind, engine::types::ability::AbilityKind::Activated))
        .map(|(i, _)| i)
        .nth(2)
        .expect("Chandra has three loyalty abilities");
    let outcome = runner
        .activate(chandra, ultimate)
        .target_player(victim)
        .resolve();
    let (damage_all, deal_damage) = (
        resolved(outcome.events(), EffectKind::DamageAll),
        resolved(outcome.events(), EffectKind::DealDamage),
    );
    let state = runner.state();
    (
        state.players[0].life,
        state.players[1].life,
        state.battlefield.contains(&mine),
        state.battlefield.contains(&theirs),
        state.objects.get(&my_walker).and_then(|o| o.loyalty),
        state.objects.get(&their_walker).and_then(|o| o.loyalty),
        damage_all,
        deal_damage,
    )
}

/// 10 damage to the targeted opponent and to each creature and planeswalker
/// they control, dealt by one DamageAll; nothing of the controller's is hit.
#[test]
fn chandra_bold_pyromancer_ultimate_is_one_damage_event() {
    let (my_life, their_life, mine, theirs, my_walker, their_walker, all, single) =
        chandra_ultimate(P1);
    assert_eq!((my_life, their_life), (20, 10));
    assert!(mine, "the controller's creature is spared");
    assert!(!theirs, "their 4/4 takes 10 and dies");
    assert_eq!((my_walker, their_walker), (Some(12), Some(2)));
    assert_eq!((all, single), (1, 0), "one damage instruction, one event");
}

/// Control: aimed at its own controller, the population follows the target.
#[test]
fn chandra_bold_pyromancer_ultimate_follows_the_target() {
    let (my_life, their_life, mine, theirs, my_walker, their_walker, all, single) =
        chandra_ultimate(P0);
    assert_eq!((my_life, their_life), (10, 20));
    assert!(!mine);
    assert!(theirs);
    assert_eq!((my_walker, their_walker), (Some(2), Some(12)));
    assert_eq!((all, single), (1, 0));
}

const FLAME_WAVE: &str = "Flame Wave deals 4 damage to target player or planeswalker and each creature that player or that planeswalker's controller controls.";

/// P0 casts Flame Wave at P1's planeswalker (`at_walker`) or at P1. Returns
/// (P1 life, P1's walker loyalty, damage on P1's creature, damage on P0's
/// creature, DamageAll resolutions, DealDamage resolutions).
fn flame_wave(at_walker: bool) -> (i32, Option<u32>, u32, u32, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let theirs = scenario.add_creature(P1, "Theirs", 0, 9).id();
    let mine = scenario.add_creature(P0, "Mine", 0, 9).id();
    let walker = scenario
        .add_planeswalker_from_oracle(P1, "Their Walker", "Test", 9, "+1: You gain 1 life.")
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Flame Wave", false, FLAME_WAVE)
        .id();
    let mut runner = scenario.build();
    let cast = runner.cast(spell);
    let outcome = if at_walker {
        cast.target_objects(&[walker]).resolve()
    } else {
        cast.target_player(P1).resolve()
    };
    (
        runner.state().players[1].life,
        runner.state().objects.get(&walker).and_then(|o| o.loyalty),
        outcome.damage_marked(theirs),
        outcome.damage_marked(mine),
        resolved(outcome.events(), EffectKind::DamageAll),
        resolved(outcome.events(), EffectKind::DealDamage),
    )
}

/// Aimed at the planeswalker: it and its controller's creature take 4 in one
/// event; the controller's life and the caster's creature are untouched.
#[test]
fn flame_wave_at_a_planeswalker_hits_it_and_its_controllers_creatures() {
    assert_eq!(flame_wave(true), (20, Some(5), 4, 0, 1, 0));
}

/// Control: aimed at the player, the player and their creature take 4 and the
/// planeswalker is untouched.
#[test]
fn flame_wave_at_a_player_hits_the_player_and_their_creatures() {
    assert_eq!(flame_wave(false), (16, Some(9), 4, 0, 1, 0));
}

// ---------------------------------------------------------------------------
// Council's dilemma whose per-choice instruction runs on past its vote
// sentence, and a "<card> … for each <choice> vote" pick (CR 701.38 +
// CR 608.2c): Selvala's Stampede
// ---------------------------------------------------------------------------

const SELVALAS_STAMPEDE: &str = "Council's dilemma \u{2014} Starting with you, each player votes for wild or free. Reveal cards from the top of your library until you reveal a creature card for each wild vote. Put those creature cards onto the battlefield, then shuffle the rest into your library. You may put a permanent card from your hand onto the battlefield for each free vote.";

/// Where the staged cards ended after Selvala's Stampede resolved with `votes`
/// (P0's ballot first, then P1's), P0 accepting every "you may" and picking
/// every offered card.
#[derive(Debug, PartialEq)]
struct Stampede {
    library_creatures: [Zone; 3],
    hand_permanents: [Zone; 2],
    library_lands_in_library: bool,
}

fn selvalas_stampede(votes: [&str; 2]) -> Stampede {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    // Library, top first: Land A, Wild One, Land B, Wild Two, Wild Three, Land C.
    let land_c = scenario.add_land_to_library_top(P0, "Land C").id();
    let wild_three = scenario
        .add_creature_to_library_top(P0, "Wild Three", 3, 3)
        .id();
    let wild_two = scenario
        .add_creature_to_library_top(P0, "Wild Two", 2, 2)
        .id();
    let land_b = scenario.add_land_to_library_top(P0, "Land B").id();
    let wild_one = scenario
        .add_creature_to_library_top(P0, "Wild One", 1, 1)
        .id();
    let land_a = scenario.add_land_to_library_top(P0, "Land A").id();
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let hand_bear = scenario.add_creature_to_hand(P0, "Hand Bear", 2, 2).id();
    let hand_ox = scenario.add_creature_to_hand(P0, "Hand Ox", 3, 3).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Selvala's Stampede", false, SELVALAS_STAMPEDE)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).commit();
    for _ in 0..12 {
        if matches!(runner.state().waiting_for, WaitingFor::VoteChoice { .. })
            || runner.act(GameAction::PassPriority).is_err()
        {
            break;
        }
    }
    for vote in votes {
        runner
            .act(GameAction::ChooseOption {
                choice: vote.to_string(),
            })
            .expect("the vote is cast");
    }
    for _ in 0..6 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::EffectZoneChoice { cards, count, .. } => GameAction::SelectCards {
                cards: cards.iter().copied().take(*count).collect(),
            },
            _ => break,
        };
        runner.act(action).expect("the prompt is answered");
    }
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
    let zone = |id| runner.state().objects[&id].zone;
    Stampede {
        library_creatures: [zone(wild_one), zone(wild_two), zone(wild_three)],
        hand_permanents: [zone(hand_bear), zone(hand_ox)],
        library_lands_in_library: [land_a, land_b, land_c]
            .into_iter()
            .all(|id| zone(id) == Zone::Library),
    }
}

#[test]
fn selvalas_stampede_two_wild_votes_put_two_revealed_creatures_onto_the_battlefield() {
    assert_eq!(
        selvalas_stampede(["wild", "wild"]),
        Stampede {
            library_creatures: [Zone::Battlefield, Zone::Battlefield, Zone::Library],
            hand_permanents: [Zone::Hand, Zone::Hand],
            library_lands_in_library: true,
        }
    );
}

#[test]
fn selvalas_stampede_a_free_vote_puts_one_permanent_from_hand_onto_the_battlefield() {
    let stampede = selvalas_stampede(["wild", "free"]);
    assert_eq!(
        stampede.library_creatures,
        [Zone::Battlefield, Zone::Library, Zone::Library]
    );
    assert!(stampede.library_lands_in_library);
    // One free vote: up to one permanent card from hand, not both.
    let mut hand = stampede.hand_permanents.to_vec();
    hand.sort_by_key(|zone| *zone == Zone::Hand);
    assert_eq!(hand, [Zone::Battlefield, Zone::Hand]);
}

#[test]
fn selvalas_stampede_two_free_votes_put_both_permanents_from_hand() {
    assert_eq!(
        selvalas_stampede(["free", "free"]),
        Stampede {
            library_creatures: [Zone::Library, Zone::Library, Zone::Library],
            hand_permanents: [Zone::Battlefield, Zone::Battlefield],
            library_lands_in_library: true,
        }
    );
}

// ---------------------------------------------------------------------------
// ", then <instruction>" continuing a vote tally (CR 701.38 + CR 608.2c):
// Fateful Tempest
// ---------------------------------------------------------------------------

const FATEFUL_TEMPEST: &str = "Council's dilemma \u{2014} Starting with you, each player votes for past or present. You mill a card for each past vote, then Fateful Tempest deals damage to each opponent equal to the total mana value of cards milled this way. Exile the top card of your library for each present vote. Until the end of your next turn, you may play the exiled cards.";

/// After Fateful Tempest resolved with `votes` (P0's ballot first): the life
/// totals, where the library's top two cards went (a mana value 2 spell over a
/// land), and whether that land can be played from exile.
#[derive(Debug, PartialEq)]
struct Tempest {
    life: [i32; 2],
    top_spell: Zone,
    second_land: Zone,
    land_played_from_exile: bool,
}

fn fateful_tempest(votes: [&str; 2]) -> Tempest {
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_card_to_library_top(P0, "Library Bottom");
    let land = scenario.add_land_to_library_top(P0, "Tempest Land").id();
    let spell_two = scenario
        .add_spell_to_library_top(P0, "Two Drop", false)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let tempest = scenario
        .add_spell_to_hand_from_oracle(P0, "Fateful Tempest", false, FATEFUL_TEMPEST)
        .id();
    let mut runner = scenario.build();
    runner.cast(tempest).commit();
    for _ in 0..12 {
        if matches!(runner.state().waiting_for, WaitingFor::VoteChoice { .. })
            || runner.act(GameAction::PassPriority).is_err()
        {
            break;
        }
    }
    for vote in votes {
        runner
            .act(GameAction::ChooseOption {
                choice: vote.to_string(),
            })
            .expect("the vote is cast");
    }
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
    let life = [
        runner.state().players[0].life,
        runner.state().players[1].life,
    ];
    let zone = |runner: &engine::game::scenario::GameRunner, id| runner.state().objects[&id].zone;
    let (top_spell, second_land) = (zone(&runner, spell_two), zone(&runner, land));
    let card_id = runner.state().objects[&land].card_id;
    let land_played_from_exile = second_land == Zone::Exile
        && runner
            .act(GameAction::PlayLand {
                object_id: land,
                card_id,
            })
            .is_ok()
        && zone(&runner, land) == Zone::Battlefield;
    Tempest {
        life,
        top_spell,
        second_land,
        land_played_from_exile,
    }
}

#[test]
fn fateful_tempest_past_votes_mill_and_burn_for_the_milled_mana_value() {
    // Two past votes mill the top two cards: mana value 2 + 0 = 2 damage to
    // the opponent only.
    assert_eq!(
        fateful_tempest(["past", "past"]),
        Tempest {
            life: [20, 18],
            top_spell: Zone::Graveyard,
            second_land: Zone::Graveyard,
            land_played_from_exile: false,
        }
    );
}

#[test]
fn fateful_tempest_present_votes_exile_cards_you_may_play() {
    assert_eq!(
        fateful_tempest(["present", "present"]),
        Tempest {
            life: [20, 20],
            top_spell: Zone::Exile,
            second_land: Zone::Exile,
            land_played_from_exile: true,
        }
    );
}

#[test]
fn fateful_tempest_split_vote_mills_one_then_exiles_the_next() {
    assert_eq!(
        fateful_tempest(["past", "present"]),
        Tempest {
            life: [20, 18],
            top_spell: Zone::Graveyard,
            second_land: Zone::Exile,
            land_played_from_exile: true,
        }
    );
}

// ---------------------------------------------------------------------------
// Join forces with the turn-order anchor after the subject (CR 101.4):
// Mana-Charged Dragon
// ---------------------------------------------------------------------------

const MANA_CHARGED_DRAGON: &str = "Flying, trample\nJoin forces \u{2014} Whenever this creature attacks or blocks, each player starting with you may pay any amount of mana. This creature gets +X/+0 until end of turn, where X is the total amount of mana paid this way.";

/// Attack with Mana-Charged Dragon (5/5); each player has three colorless mana
/// floating when the trigger resolves and pays `payments` in turn order.
/// Returns the order the payment prompts came in and the Dragon's power then.
fn mana_charged_dragon_attack(payments: [u32; 2]) -> (Vec<PlayerId>, i32) {
    use engine::game::combat::AttackTarget;
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let dragon = scenario
        .add_creature_from_oracle(P0, "Mana-Charged Dragon", 5, 5, MANA_CHARGED_DRAGON)
        .id();
    let mut runner = scenario.build();
    for _ in 0..20 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass toward combat");
    }
    runner
        .declare_attackers(&[(dragon, AttackTarget::Player(P1))])
        .expect("the Dragon attacks");
    assert_eq!(runner.state().stack.len(), 1, "the join forces trigger");
    for player in [0, 1] {
        for _ in 0..3 {
            runner.state_mut().players[player]
                .mana_pool
                .add(ManaUnit::new(ManaType::Colorless, dragon, false, vec![]));
        }
    }
    let mut payers = Vec::new();
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::PayAmountChoice { player, .. } => {
                payers.push(player);
                let amount = payments[player.0 as usize];
                runner
                    .act(GameAction::SubmitPayAmount { amount })
                    .expect("the payment is made");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert!(runner.state().stack.is_empty());
    (payers, runner.state().objects[&dragon].power.unwrap())
}

#[test]
fn mana_charged_dragon_gets_the_total_mana_every_player_paid() {
    // You pay 2, the opponent pays 1: +3/+0, you are asked first.
    assert_eq!(mana_charged_dragon_attack([2, 1]), (vec![P0, P1], 8));
}

#[test]
fn mana_charged_dragon_unpaid_join_forces_leaves_it_unchanged() {
    assert_eq!(mana_charged_dragon_attack([0, 0]), (vec![P0, P1], 5));
}
