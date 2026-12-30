//! Coverage block jog19 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{ChosenAttribute, TargetRef};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

// ---------------------------------------------------------------------------
// Taste of Paradise {3}{G} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const TASTE_OF_PARADISE: &str = "As an additional cost to cast this spell, you may pay {1}{G} \
any number of times.\nYou gain 3 life plus an additional 3 life for each additional {1}{G} you \
paid.";

/// Casts Taste of Paradise from eight Forests, paying the {1}{G} additional
/// cost `repeats` times. Returns the life gained and the Forests left untapped.
fn taste_of_paradise(repeats: u32) -> (i32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let forests: Vec<_> = (0..8)
        .map(|_| sc.add_basic_land(P0, engine::types::mana::ManaColor::Green))
        .collect();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Taste of Paradise", false, TASTE_OF_PARADISE)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    let mut runner = sc.build();
    let before = runner.state().players[0].life;
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut paid = 0;
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalCostChoice { .. } => {
                // CR 601.2b: the caster announces each further payment.
                let pay = paid < repeats;
                paid += u32::from(pay);
                act(
                    &mut runner,
                    GameAction::DecideOptionalCost {
                        index: if pay { 0 } else { 1 },
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                let untapped = forests
                    .iter()
                    .filter(|id| !runner.state().objects[id].tapped)
                    .count();
                return (runner.state().players[0].life - before, untapped);
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("Taste of Paradise never resolved");
}

#[test]
fn taste_of_paradise_gains_three_more_life_per_extra_payment() {
    // CR 601.2f: two extra {1}{G} payments cost 4 more mana: 8 of 8 Forests.
    assert_eq!(taste_of_paradise(2), (9, 0));
}

#[test]
fn taste_of_paradise_without_extra_payments_gains_three() {
    assert_eq!(taste_of_paradise(0), (3, 4));
}

// ---------------------------------------------------------------------------
// Psychic Allergy {3}{U}{U} Enchantment, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const PSYCHIC_ALLERGY: &str = "As this enchantment enters, choose a color.\nAt the beginning of \
each opponent's upkeep, this enchantment deals X damage to that player, where X is the number of \
nontoken permanents of the chosen color they control.\nAt the beginning of your upkeep, destroy \
this enchantment unless you sacrifice two Islands.";

/// P0's Psychic Allergy names `color`. P1 controls two blue creatures, a blue
/// token and a red creature; P0 controls a blue creature. Runs from P0's end
/// step to P1's upkeep trigger and returns the damage P1 and P0 took.
fn psychic_allergy(color: ManaColor) -> (i32, i32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::End);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let allergy = sc
        .add_enchantment_from_oracle(P0, "Psychic Allergy", PSYCHIC_ALLERGY)
        .id();
    sc.add_creature(P1, "Drake", 2, 2)
        .with_color(vec![ManaColor::Blue]);
    sc.add_creature(P1, "Merfolk", 1, 1)
        .with_color(vec![ManaColor::Blue]);
    let token = sc
        .add_creature(P1, "Illusion", 1, 1)
        .with_color(vec![ManaColor::Blue])
        .id();
    sc.add_creature(P1, "Goblin", 1, 1)
        .with_color(vec![ManaColor::Red]);
    sc.add_creature(P0, "Sprite", 1, 1)
        .with_color(vec![ManaColor::Blue]);
    let mut runner = sc.build();
    // CR 614.12: the color chosen as it entered.
    runner
        .state_mut()
        .objects
        .get_mut(&allergy)
        .unwrap()
        .chosen_attributes
        .push(ChosenAttribute::Color(color));
    // CR 111.1: the Illusion is a token.
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    let life = |runner: &GameRunner| {
        (
            runner.state().players[1].life,
            runner.state().players[0].life,
        )
    };
    let before = life(&runner);
    runner.advance_to_phase(Phase::Upkeep);
    assert_eq!(runner.state().active_player, P1);
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let after = life(&runner);
    (before.0 - after.0, before.1 - after.1)
}

#[test]
fn psychic_allergy_counts_that_players_nontoken_permanents_of_the_color() {
    // CR 603.2 + CR 109.4: two blue nontoken permanents P1 controls; not the
    // token, not P0's Sprite.
    assert_eq!(psychic_allergy(ManaColor::Blue), (2, 0));
}

#[test]
fn psychic_allergy_reads_the_chosen_color() {
    assert_eq!(psychic_allergy(ManaColor::Red), (1, 0));
}

// ---------------------------------------------------------------------------
// Magus of the Mind {4}{U}{U} Creature — Human Wizard, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const MAGUS_OF_THE_MIND: &str = "{U}, {T}, Sacrifice this creature: Shuffle your library, then \
exile the top X cards, where X is one plus the number of spells cast this turn. Until end of \
turn, you may play lands and cast spells from among cards exiled this way without paying their \
mana costs.";

/// P0 casts `spells` free instants and, with `opponent_cast`, P1 is credited
/// with one more cast; then P0 activates Magus of the Mind. Returns how many of P0's library
/// cards were exiled.
fn magus_of_the_mind(spells: usize, opponent_cast: bool) -> usize {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(
        P0,
        &[
            "Card 1", "Card 2", "Card 3", "Card 4", "Card 5", "Card 6", "Card 7", "Card 8",
        ],
    );
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    sc.add_basic_land(P0, ManaColor::Blue);
    let magus = sc
        .add_creature_from_oracle(P0, "Magus of the Mind", 4, 3, MAGUS_OF_THE_MIND)
        .id();
    let sparks: Vec<_> = (0..spells)
        .map(|i| {
            sc.add_spell_to_hand_from_oracle(P0, &format!("Spark {i}"), true, "You gain 1 life.")
                .with_mana_cost(ManaCost::Cost {
                    generic: 0,
                    shards: vec![],
                })
                .id()
        })
        .collect();
    let mut runner = sc.build();
    let resolve = |runner: &mut GameRunner| {
        for _ in 0..12 {
            match runner.state().waiting_for.clone() {
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
                WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                    act(runner, GameAction::PassPriority)
                }
                other => panic!("unexpected prompt: {other:?}"),
            }
        }
        panic!("the stack never emptied");
    };
    for spark in &sparks {
        let card_id = runner.state().objects[spark].card_id;
        act(
            &mut runner,
            GameAction::CastSpell {
                object_id: *spark,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            },
        );
        resolve(&mut runner);
    }
    if opponent_cast {
        // CR 601.2i: credit P1 with one cast this turn (a copy of the cast
        // record of a spell actually cast in this game).
        let state = runner.state_mut();
        let record = state.spells_cast_this_turn_by_player[&P0][0].clone();
        state
            .spells_cast_this_turn_by_player
            .entry(P1)
            .or_default()
            .push_back(record);
    }
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: magus,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    resolve(&mut runner);
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.owner == P0 && o.zone == Zone::Exile)
        .count()
}

#[test]
fn magus_of_the_mind_exiles_one_plus_every_players_spells() {
    // CR 601.2i: two spells P0 cast and one P1 cast: X = 1 + 3.
    assert_eq!(magus_of_the_mind(2, true), 4);
}

#[test]
fn magus_of_the_mind_with_no_spells_exiles_one() {
    assert_eq!(magus_of_the_mind(0, false), 1);
}

// ---------------------------------------------------------------------------
// Spoils of the Vault {B} Instant, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const SPOILS_OF_THE_VAULT: &str = "Choose a card name. Reveal cards from the top of your library \
until you reveal a card with that name, then put that card into your hand. Exile all other cards \
revealed this way, and you lose 1 life for each of the exiled cards.";

/// P0's library from the top: three fillers, then a Prize. Casts Spoils of
/// the Vault naming `name`. Returns (life lost, Prize in hand, cards exiled).
fn spoils_of_the_vault(name: &str) -> (i32, bool, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C", "Prize", "Last"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Spoils of the Vault", true, SPOILS_OF_THE_VAULT)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    // CR 201.4: a chosen name must name a card in the Oracle reference; the
    // test library's names stand in for that reference here.
    runner.state_mut().all_card_names = ["Filler A", "Filler B", "Filler C", "Prize", "Last"]
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .into();
    let before = runner.state().players[0].life;
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { player, .. } => {
                assert_eq!(player, P0);
                act(
                    &mut runner,
                    GameAction::ChooseOption {
                        choice: name.to_string(),
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    let prize_in_hand = state
        .objects
        .values()
        .any(|o| o.name == "Prize" && o.zone == Zone::Hand);
    let exiled = state
        .objects
        .values()
        .filter(|o| o.owner == P0 && o.zone == Zone::Exile)
        .count();
    (before - state.players[0].life, prize_in_hand, exiled)
}

#[test]
fn spoils_of_the_vault_loses_one_life_per_exiled_card() {
    // CR 608.2c: three fillers revealed before the Prize are exiled.
    assert_eq!(spoils_of_the_vault("Prize"), (3, true, 3));
}

#[test]
fn spoils_of_the_vault_naming_the_top_card_exiles_nothing() {
    assert_eq!(spoils_of_the_vault("Filler A"), (0, false, 0));
}

// ---------------------------------------------------------------------------
// Kyren Toy {3} Artifact, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const KYREN_TOY: &str = "{1}, {T}: Put a charge counter on this artifact.\n{T}, Remove X charge \
counters from this artifact: Add an amount of {C} equal to X plus one.";

/// Kyren Toy with three charge counters; activates its mana ability removing
/// `x` counters. Returns (colorless mana added, counters left).
fn kyren_toy(x: u32) -> (usize, u32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let toy = sc.add_artifact_from_oracle(P0, "Kyren Toy", KYREN_TOY).id();
    sc.with_counter(toy, CounterType::Generic("charge".to_string()), 3);
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: toy,
            ability_index: 1,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseXValue { .. } => {
                act(&mut runner, GameAction::ChooseX { value: x });
            }
            // CR 107.3a: X is the number of counters removed for the cost.
            WaitingFor::PayAmountChoice { .. } => {
                act(&mut runner, GameAction::SubmitPayAmount { amount: x });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    let colorless = state.players[0].mana_pool.count_color(ManaType::Colorless);
    let left = state.objects[&toy]
        .counters
        .get(&CounterType::Generic("charge".to_string()))
        .copied()
        .unwrap_or(0);
    (colorless, left)
}

#[test]
fn kyren_toy_adds_x_plus_one_colorless() {
    // CR 107.3a: X = 2 counters removed adds 3 {C}.
    assert_eq!(kyren_toy(2), (3, 1));
}

#[test]
fn kyren_toy_removing_no_counters_adds_one() {
    assert_eq!(kyren_toy(0), (1, 3));
}

// ---------------------------------------------------------------------------
// Jagged Poppet {1}{B}{R} Creature — Ogre Warrior 3/2, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const JAGGED_POPPET: &str = "Whenever this creature is dealt damage, discard that many cards.\n\
Hellbent — Whenever this creature deals combat damage to a player, if you have no cards in hand, \
that player discards cards equal to the damage.";

/// Jagged Poppet attacks P1 unblocked. P1 holds five cards; P0 holds
/// `p0_hand` cards. Returns how many cards P1 discarded.
fn jagged_poppet(p0_hand: usize) -> usize {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let poppet = sc
        .add_creature_from_oracle(P0, "Jagged Poppet", 3, 2, JAGGED_POPPET)
        .id();
    let mine: Vec<String> = (0..p0_hand).map(|i| format!("Mine {i}")).collect();
    let mine: Vec<&str> = mine.iter().map(String::as_str).collect();
    sc.with_cards_in_hand(P0, &mine);
    sc.with_cards_in_hand(
        P1,
        &["Theirs 1", "Theirs 2", "Theirs 3", "Theirs 4", "Theirs 5"],
    );
    let mut runner = sc.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .declare_attackers(&[(poppet, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declare attackers");
    let hand = |runner: &GameRunner| {
        runner
            .state()
            .objects
            .values()
            .filter(|o| o.owner == P1 && o.zone == Zone::Hand)
            .count()
    };
    for _ in 0..40 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::DiscardChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!(player, P1);
                act(
                    &mut runner,
                    GameAction::SelectCards {
                        cards: cards.into_iter().take(count).collect(),
                    },
                );
            }
            WaitingFor::DeclareBlockers { .. } => act(
                &mut runner,
                GameAction::DeclareBlockers {
                    assignments: Vec::new(),
                },
            ),
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    5 - hand(&runner)
}

#[test]
fn jagged_poppet_hellbent_discards_equal_to_the_damage() {
    // CR 608.2h: 3 combat damage, so P1 discards 3.
    assert_eq!(jagged_poppet(0), 3);
}

#[test]
fn jagged_poppet_without_hellbent_discards_nothing() {
    assert_eq!(jagged_poppet(1), 0);
}

// ---------------------------------------------------------------------------
// Custodi Soulcaller {1}{W}{W} Creature — Human Cleric 1/2, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const CUSTODI_SOULCALLER: &str = "Melee (Whenever this creature attacks, it gets +1/+1 until end \
of turn for each opponent you attacked this combat.)\nWhenever this creature attacks, return \
target creature card with mana value X or less from your graveyard to the battlefield, where X \
is the number of players you attacked this combat.";

/// Three players. The Soulcaller attacks P1; a Bear attacks P2 when `both`.
/// P0's graveyard holds creature cards of mana value 1, 2 and 3. When the
/// return trigger asks for a target, picks the Two Drop. Returns the cards the
/// prompt offered (empty when a lone legal card was picked for P0) and the
/// graveyard cards that reached the battlefield.
fn soulcaller(both: bool) -> (Vec<String>, Vec<String>) {
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 20);
    sc.at_phase(Phase::PreCombatMain);
    for player in [P0, P1, p2] {
        sc.with_library_top(player, &["Filler A", "Filler B"]);
    }
    let soulcaller = sc
        .add_creature_from_oracle(P0, "Custodi Soulcaller", 1, 2, CUSTODI_SOULCALLER)
        .id();
    let bear = sc.add_creature(P0, "Bear", 2, 2).id();
    let mut dead = Vec::new();
    for (name, generic) in [("One Drop", 1), ("Two Drop", 2), ("Three Drop", 3)] {
        dead.push(
            sc.add_creature_to_graveyard(P0, name, 2, 2)
                .with_mana_cost(ManaCost::Cost {
                    generic,
                    shards: vec![],
                })
                .id(),
        );
    }
    let mut runner = sc.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    let mut attacks = vec![(soulcaller, engine::game::combat::AttackTarget::Player(P1))];
    if both {
        attacks.push((bear, engine::game::combat::AttackTarget::Player(p2)));
    }
    runner
        .declare_attackers(&attacks)
        .expect("declare attackers");
    let mut offered = Vec::new();
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection {
                target_slots,
                selection,
                ..
            }
            | WaitingFor::TriggerTargetSelection {
                target_slots,
                selection,
                ..
            } => {
                let legal = target_slots[selection.current_slot].legal_targets.clone();
                let state = runner.state();
                offered = legal
                    .iter()
                    .filter_map(|t| match t {
                        TargetRef::Object(id) => Some(state.objects[id].name.clone()),
                        _ => None,
                    })
                    .collect();
                offered.sort();
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(dead[1])],
                    },
                );
            }
            WaitingFor::OrderTriggers { triggers, .. } => act(
                &mut runner,
                GameAction::OrderTriggers {
                    order: (0..triggers.len()).collect(),
                },
            ),
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    let returned = dead
        .iter()
        .filter(|id| state.objects[id].zone == Zone::Battlefield)
        .map(|id| state.objects[id].name.clone())
        .collect();
    (offered, returned)
}

#[test]
fn custodi_soulcaller_counts_both_players_attacked_this_combat() {
    // CR 508.6: attacking P1 and P2 makes X = 2; the mana value 3 card is
    // never offered.
    assert_eq!(
        soulcaller(true),
        (
            vec!["One Drop".to_string(), "Two Drop".to_string()],
            vec!["Two Drop".to_string()]
        )
    );
}

#[test]
fn custodi_soulcaller_attacking_one_player_returns_mana_value_one() {
    // X = 1: only the One Drop is legal, so it is the target.
    assert_eq!(soulcaller(false), (vec![], vec!["One Drop".to_string()]));
}

// ---------------------------------------------------------------------------
// Bladecoil Serpent {X}{6} Artifact Creature — Serpent 5/4, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const BLADECOIL_SERPENT: &str = "When this creature enters, for each {U}{U} spent to cast it, \
draw a card.\nWhen this creature enters, for each {B}{B} spent to cast it, each opponent \
discards a card.\nWhen this creature enters, for each {R}{R} spent to cast it, it gets +1/+0 and \
gains trample and haste until end of turn.";

/// Casts Bladecoil Serpent with X = 0 from `islands` Islands and
/// `6 - islands` Swamps. Returns (cards P0 drew, cards P1 discarded).
fn bladecoil(islands: usize) -> (usize, usize) {
    let lands: Vec<ManaColor> = (0..6)
        .map(|i| {
            if i < islands {
                ManaColor::Blue
            } else {
                ManaColor::Black
            }
        })
        .collect();
    let (drawn, discarded, _, _) = bladecoil_from(&lands);
    (drawn, discarded)
}

/// Casts Bladecoil Serpent with X = 0 from one basic land of each listed
/// colour. Returns (cards P0 drew, cards P1 discarded, the Serpent's power,
/// whether it has trample).
fn bladecoil_from(lands: &[ManaColor]) -> (usize, usize, i32, bool) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1", "Card 2", "Card 3", "Card 4"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    for color in lands {
        sc.add_basic_land(P0, *color);
    }
    sc.with_cards_in_hand(P1, &["Theirs 1", "Theirs 2", "Theirs 3", "Theirs 4"]);
    let serpent = sc
        .add_creature_to_hand_from_oracle(P0, "Bladecoil Serpent", 5, 4, BLADECOIL_SERPENT)
        .as_artifact_creature()
        .with_mana_cost(ManaCost::Cost {
            generic: 6,
            shards: vec![ManaCostShard::X],
        })
        .id();
    let mut runner = sc.build();
    let hand = |runner: &GameRunner, player| {
        runner
            .state()
            .objects
            .values()
            .filter(|o| o.owner == player && o.zone == Zone::Hand)
            .count()
    };
    let p1_before = hand(&runner, P1);
    // The Serpent itself leaves P0's hand.
    let p0_before = hand(&runner, P0) - 1;
    let card_id = runner.state().objects[&serpent].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: serpent,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseXValue { .. } => act(&mut runner, GameAction::ChooseX { value: 0 }),
            WaitingFor::OrderTriggers { triggers, .. } => act(
                &mut runner,
                GameAction::OrderTriggers {
                    order: (0..triggers.len()).collect(),
                },
            ),
            WaitingFor::DiscardChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!(player, P1);
                act(
                    &mut runner,
                    GameAction::SelectCards {
                        cards: cards.into_iter().take(count).collect(),
                    },
                );
            }
            WaitingFor::Priority { .. }
                if runner.state().stack.is_empty()
                    && runner.state().objects[&serpent].zone == Zone::Battlefield =>
            {
                break
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let serpent_now = &runner.state().objects[&serpent];
    (
        hand(&runner, P0) - p0_before,
        p1_before - hand(&runner, P1),
        serpent_now.power.unwrap_or(0),
        serpent_now.has_keyword(&engine::types::keywords::Keyword::Trample),
    )
}

#[test]
fn bladecoil_serpent_counts_pairs_of_each_color_spent() {
    // CR 107.1a: {U}{U} once and {B}{B} twice from 2 Islands and 4 Swamps.
    assert_eq!(bladecoil(2), (1, 2));
}

#[test]
fn bladecoil_serpent_red_pairs_pump_and_grant_trample() {
    // CR 106.3 + CR 601.2h: two {R}{R} pairs: +2/+0 and trample.
    let red = [ManaColor::Red; 4];
    let lands: Vec<ManaColor> = red.into_iter().chain([ManaColor::Black; 2]).collect();
    let (_, _, power, trample) = bladecoil_from(&lands);
    assert_eq!((power, trample), (7, true));
    // No {R}{R}: no pump and no trample.
    let (_, _, power, trample) = bladecoil_from(&[ManaColor::Black; 6]);
    assert_eq!((power, trample), (5, false));
}

#[test]
fn bladecoil_serpent_an_unpaired_mana_counts_nothing() {
    // One {U} is no {U}{U}; five {B} are two {B}{B}.
    assert_eq!(bladecoil(1), (0, 2));
}

// ---------------------------------------------------------------------------
// Tobias, Doomed Conqueror {2}{W}{U} Legendary Creature — Human Soldier 3/2,
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const TOBIAS: &str = "Flash\nWhen Tobias dies, for each nontoken creature you controlled that \
died this turn, create a 2/2 black Zombie creature token.";

/// P0 controls Tobias, `bears` nontoken Bears and a creature token; P1
/// controls a Bear. P0 casts "Destroy all creatures." Returns the Zombie
/// tokens P0 controls afterwards.
fn tobias_zombies(bears: usize) -> usize {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Tobias, Doomed Conqueror", 3, 2, TOBIAS);
    for i in 0..bears {
        sc.add_creature(P0, &format!("Bear {i}"), 2, 2);
    }
    let token = sc.add_creature(P0, "Soldier Token", 1, 1).id();
    sc.add_creature(P1, "Their Bear", 2, 2);
    let wrath = sc
        .add_spell_to_hand_from_oracle(P0, "Wrath", false, "Destroy all creatures.")
        .id();
    let mut runner = sc.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    runner.cast(wrath).free_cast().resolve();
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.controller == P0 && o.zone == Zone::Battlefield && o.name.contains("Zombie"))
        .count()
}

#[test]
fn tobias_counts_each_nontoken_creature_you_controlled_that_died() {
    // CR 700.4 + CR 109.5: the two Bears and Tobias itself; the token and
    // the opponent's Bear do not count.
    assert_eq!(tobias_zombies(2), 3);
}

#[test]
fn tobias_alone_makes_one_zombie() {
    assert_eq!(tobias_zombies(0), 1);
}

// ---------------------------------------------------------------------------
// Clay Champion {X}{4} Artifact Creature — Construct 2/2, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const CLAY_CHAMPION: &str = "This creature enters with three +1/+1 counters on it for each \
{G}{G} spent to cast it.\nWhen this creature enters, choose up to two other target creatures you \
control. For each {W}{W} spent to cast this creature, put a +1/+1 counter on each of them.";

/// Casts Clay Champion with X = 0 from `forests` Forests and `4 - forests`
/// Plains, targeting both of P0's Bears. Returns the +1/+1 counters on the
/// Champion and on each Bear.
fn clay_champion(forests: usize) -> (u32, u32, u32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    for i in 0..4 {
        let color = if i < forests {
            ManaColor::Green
        } else {
            ManaColor::White
        };
        sc.add_basic_land(P0, color);
    }
    let bear_a = sc.add_creature(P0, "Bear A", 2, 2).id();
    let bear_b = sc.add_creature(P0, "Bear B", 2, 2).id();
    let champion = sc
        .add_creature_to_hand_from_oracle(P0, "Clay Champion", 2, 2, CLAY_CHAMPION)
        .as_artifact_creature()
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::X],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&champion].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: champion,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseXValue { .. } => act(&mut runner, GameAction::ChooseX { value: 0 }),
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => act(
                &mut runner,
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(bear_a), TargetRef::Object(bear_b)],
                },
            ),
            WaitingFor::Priority { .. }
                if runner.state().stack.is_empty()
                    && runner.state().objects[&champion].zone == Zone::Battlefield =>
            {
                break
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let counters = |id| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (counters(champion), counters(bear_a), counters(bear_b))
}

#[test]
fn clay_champion_counts_green_and_white_pairs() {
    // CR 106.3 + CR 601.2h: {G}{G} once (3 counters) and {W}{W} once (one
    // counter on each chosen Bear).
    assert_eq!(clay_champion(2), (3, 1, 1));
}

#[test]
fn clay_champion_all_green_puts_nothing_on_the_bears() {
    // Two {G}{G} pairs: six counters; no {W}{W} pair.
    assert_eq!(clay_champion(4), (6, 0, 0));
}
