//! Cobertura (faixa A, bloco jog4): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{CastPaymentMode, GameRng, PileSide, WaitingFor};
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Each player's own coin (CR 705.1 + CR 705.2): Goblin Assassin
// ---------------------------------------------------------------------------

const GOBLIN_ASSASSIN: &str = "Whenever this creature or another Goblin enters, each player flips a coin. Each player whose coin comes up tails sacrifices a creature of their choice.";

/// Outcome of casting Goblin Assassin with the RNG reset to one seed: the
/// players whose coin came up tails (in the engine's flip vocabulary, a lost
/// flip), whether each player still has their creature, and how many coins
/// were flipped.
struct Flips {
    tails: Vec<PlayerId>,
    assassin_kept: bool,
    bear_kept: bool,
    coins: usize,
}

/// P0 casts Goblin Assassin; P1 controls a Bear. Each player controls exactly
/// one creature when the trigger resolves, so the sacrifice needs no choice.
fn assassin_enters(seed: u64) -> Flips {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let assassin = scenario
        .add_creature_to_hand_from_oracle(P0, "Goblin Assassin", 2, 2, GOBLIN_ASSASSIN)
        .with_subtypes(vec!["Goblin", "Assassin"])
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    let mut committed = runner.cast(assassin).commit();
    let state = committed.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
    let outcome = committed.resolve();
    let flips: Vec<(PlayerId, bool)> = outcome
        .events()
        .iter()
        .filter_map(|event| match event {
            GameEvent::CoinFlipped { player_id, won } => Some((*player_id, *won)),
            _ => None,
        })
        .collect();
    assert!(runner.state().stack.is_empty(), "the trigger resolved");
    let state = runner.state();
    Flips {
        tails: flips
            .iter()
            .filter(|(_, won)| !won)
            .map(|(player, _)| *player)
            .collect(),
        assassin_kept: state.objects[&assassin].zone == Zone::Battlefield,
        bear_kept: state.objects[&bear].zone == Zone::Battlefield,
        coins: flips.len(),
    }
}

/// CR 705.1 + CR 608.2c: every player flips, and only the players whose coin
/// came up tails sacrifice; a player whose coin came up heads keeps their
/// creature. Across seeds the four outcomes all occur.
#[test]
fn goblin_assassin_sacrifices_only_for_the_players_whose_coin_came_up_tails() {
    let mut seen = [[false; 2]; 2];
    for seed in 0..48 {
        let flips = assassin_enters(seed);
        assert_eq!(flips.coins, 2, "each player flips one coin (seed {seed})");
        let p0_tails = flips.tails.contains(&P0);
        let p1_tails = flips.tails.contains(&P1);
        assert_eq!(
            flips.assassin_kept, !p0_tails,
            "P0 sacrifices only on tails (seed {seed})"
        );
        assert_eq!(
            flips.bear_kept, !p1_tails,
            "P1 sacrifices only on tails (seed {seed})"
        );
        seen[usize::from(p0_tails)][usize::from(p1_tails)] = true;
    }
    assert!(
        seen.iter().flatten().all(|outcome| *outcome),
        "heads/heads, heads/tails, tails/heads and tails/tails all occur: {seen:?}"
    );
}

// ---------------------------------------------------------------------------
// Piles (CR 700.3): Bend or Break
// ---------------------------------------------------------------------------

const BEND_OR_BREAK: &str = "Each player separates all nontoken lands they control into two piles. For each player, one of their piles is chosen by one of their opponents of their choice. Destroy all lands in the chosen piles. Tap all lands in the other piles.";

/// CR 700.3 + CR 111.1: "all nontoken lands" leaves a land token out of the
/// piles: it is neither offered for separation, destroyed nor tapped, while
/// the nontoken lands of the same player are split, one pile destroyed and
/// the other tapped.
#[test]
fn bend_or_break_leaves_land_tokens_out_of_the_piles() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let lands: Vec<Vec<_>> = [P0, P1]
        .iter()
        .map(|player| {
            (0..2)
                .map(|_| scenario.add_basic_land(*player, ManaColor::Green))
                .collect()
        })
        .collect();
    let token = scenario.add_basic_land(P0, ManaColor::Green);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Bend or Break", false, BEND_OR_BREAK)
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&token)
        .expect("the token land exists")
        .is_token = true;
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
    let mut partitions = 0;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::SeparatePilesPartition {
                player, eligible, ..
            } => {
                let own = &lands[usize::from(player.0)];
                assert_eq!(eligible.len(), 2, "only nontoken lands are separated");
                assert!(!eligible.contains(&token), "the land token is not offered");
                partitions += 1;
                runner
                    .act(GameAction::SubmitPilePartition {
                        pile_a: vec![own[0]],
                    })
                    .expect("the piles are accepted");
            }
            WaitingFor::SeparatePilesChoice { .. } => {
                runner
                    .act(GameAction::ChoosePile { pile: PileSide::B })
                    .expect("the pile is accepted");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(partitions, 2, "each player separates their lands");
    let state = runner.state();
    for own in &lands {
        assert_eq!(state.objects[&own[0]].zone, Zone::Battlefield);
        assert!(state.objects[&own[0]].tapped, "the other pile is tapped");
        assert_eq!(state.objects[&own[1]].zone, Zone::Graveyard);
    }
    assert_eq!(state.objects[&token].zone, Zone::Battlefield);
    assert!(
        !state.objects[&token].tapped,
        "the land token is not tapped"
    );
}

// ---------------------------------------------------------------------------
// An opponent makes the entry choice (CR 608.2d + CR 614.1c): Callous Oppressor
// ---------------------------------------------------------------------------

const CALLOUS_OPPRESSOR: &str = "You may choose not to untap this creature during your untap step.\nAs this creature enters, an opponent chooses a creature type.\n{T}: Gain control of target creature that isn't of the chosen type for as long as this creature remains tapped.";

/// P0 casts Callous Oppressor in a three-player game. P0 picks P2 as the
/// opponent, and P2 — not P0 — names the creature type. P1 controls a Goblin
/// and an Elf; P2 names Elf.
#[test]
fn callous_oppressor_lets_the_chosen_opponent_name_the_type_it_cannot_steal() {
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let goblin = scenario
        .add_creature(P1, "Goblin Raider", 2, 2)
        .with_subtypes(vec!["Goblin"])
        .id();
    let elf = scenario
        .add_creature(P1, "Elf Scout", 1, 1)
        .with_subtypes(vec!["Elf"])
        .id();
    let oppressor = scenario
        .add_creature_to_hand_from_oracle(P0, "Callous Oppressor", 1, 2, CALLOUS_OPPRESSOR)
        .with_subtypes(vec!["Octopus"])
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&oppressor].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: oppressor,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Callous Oppressor");
    runner.advance_until_stack_empty();

    // The controller first chooses which opponent makes the choice.
    let WaitingFor::NamedChoice {
        player, options, ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected the opponent choice, got {}",
            runner.waiting_for_kind()
        );
    };
    assert_eq!(player, P0);
    assert!(options.contains(&P1.0.to_string()) && options.contains(&p2.0.to_string()));
    assert!(!options.contains(&P0.0.to_string()));
    runner
        .act(GameAction::ChooseOption {
            choice: p2.0.to_string(),
        })
        .expect("choose P2");

    // That opponent, not the controller, names the creature type.
    let WaitingFor::NamedChoice {
        player,
        choice_type,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected the creature type choice, got {}",
            runner.waiting_for_kind()
        );
    };
    assert_eq!(player, p2, "the chosen opponent names the type");
    assert!(matches!(
        choice_type,
        engine::types::ability::ChoiceType::CreatureType { .. }
    ));
    runner
        .act(GameAction::ChooseOption {
            choice: "Elf".to_string(),
        })
        .expect("P2 names Elf");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
    assert_eq!(runner.state().objects[&oppressor].zone, Zone::Battlefield);
    runner
        .state_mut()
        .objects
        .get_mut(&oppressor)
        .unwrap()
        .summoning_sick = false;

    // Control case: a creature of the chosen type is not a legal target.
    runner
        .act(GameAction::ActivateAbility {
            source_id: oppressor,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate Callous Oppressor");
    let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected target selection, got {}",
            runner.waiting_for_kind()
        );
    };
    let legal = &target_slots[0].legal_targets;
    assert!(
        !legal.contains(&TargetRef::Object(elf)),
        "an Elf is of the chosen type and cannot be targeted"
    );
    assert!(legal.contains(&TargetRef::Object(goblin)));

    // A creature of another type is stolen.
    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(goblin)],
        })
        .expect("target the Goblin");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&goblin].controller, P0);
    assert_eq!(runner.state().objects[&elf].controller, P1);
}

// ---------------------------------------------------------------------------
// You separate, an opponent chooses (CR 700.3 + CR 608.2d): Split the Spoils
// ---------------------------------------------------------------------------

const SPLIT_THE_SPOILS: &str = "Exile up to five target permanent cards from your graveyard and separate them into two piles. An opponent chooses one of those piles. Put that pile into your hand and the other into your graveyard. (Piles can be empty.)";

/// Split the Spoils cast by P0 on three permanent cards from P0's graveyard,
/// with an Instant card left out (not a permanent card). P0 puts `bear` alone
/// in pile A; `pick` names the pile the opponent chooses. Returns the zones of
/// (bear, wall, rock, instant) and the players who separated and who chose.
fn split_the_spoils(players: u8, pick: PileSide) -> ([Zone; 4], Vec<PlayerId>, Vec<PlayerId>) {
    let mut scenario = GameScenario::new_n_player(players, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature_to_graveyard(P0, "Bear", 2, 2).id();
    let wall = scenario.add_creature_to_graveyard(P0, "Wall", 0, 4).id();
    let rock = scenario.add_artifact_to_graveyard(P0, "Rock").id();
    let instant = scenario.add_spell_to_graveyard(P0, "Shock", true).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Split the Spoils", false, SPLIT_THE_SPOILS)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
    let mut separated = Vec::new();
    let mut chose = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::TargetSelection { target_slots, .. } => {
                let legal = &target_slots[0].legal_targets;
                assert!(
                    !legal.contains(&TargetRef::Object(instant)),
                    "an instant card is not a permanent card"
                );
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![
                            TargetRef::Object(bear),
                            TargetRef::Object(wall),
                            TargetRef::Object(rock),
                        ],
                    })
                    .expect("three targets");
            }
            WaitingFor::SeparatePilesPartition {
                player, eligible, ..
            } => {
                assert_eq!(eligible.len(), 3, "the three exiled cards are separated");
                separated.push(player);
                runner
                    .act(GameAction::SubmitPilePartition { pile_a: vec![bear] })
                    .expect("the piles are accepted");
            }
            WaitingFor::SeparatePilesChooseOpponent {
                player, candidates, ..
            } => {
                assert_eq!(player, P0, "the controller picks the choosing opponent");
                assert!(!candidates.contains(&P0));
                runner
                    .act(GameAction::ChoosePileOpponent {
                        opponent: *candidates.last().unwrap(),
                    })
                    .expect("an opponent is picked");
            }
            WaitingFor::SeparatePilesChoice { player, .. } => {
                chose.push(player);
                runner
                    .act(GameAction::ChoosePile { pile: pick })
                    .expect("the pile is accepted");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    let zone = |id| state.objects[&id].zone;
    (
        [zone(bear), zone(wall), zone(rock), zone(instant)],
        separated,
        chose,
    )
}

#[test]
fn split_the_spoils_you_separate_the_exiled_cards_and_an_opponent_chooses() {
    // The opponent chooses pile B (wall + rock): those go to hand, bear to the
    // graveyard.
    let (zones, separated, chose) = split_the_spoils(2, PileSide::B);
    assert_eq!(separated, vec![P0], "the caster separates the piles");
    assert_eq!(chose, vec![P1], "the opponent chooses");
    assert_eq!(
        zones,
        [Zone::Graveyard, Zone::Hand, Zone::Hand, Zone::Graveyard]
    );

    // Control: the opponent chooses pile A (bear alone).
    let (zones, _, _) = split_the_spoils(2, PileSide::A);
    assert_eq!(
        zones,
        [
            Zone::Hand,
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Graveyard
        ]
    );

    // Three players: the caster picks which opponent chooses (the last one).
    let (zones, separated, chose) = split_the_spoils(3, PileSide::A);
    assert_eq!(separated, vec![P0]);
    assert_eq!(chose, vec![PlayerId(2)], "the picked opponent chooses");
    assert_eq!(zones[0], Zone::Hand);
}

// ---------------------------------------------------------------------------
// The target player's commander casts (CR 903.8): Commander's Insight
// ---------------------------------------------------------------------------

const COMMANDERS_INSIGHT: &str = "Target player draws X cards plus an additional card for each time they've cast a commander from the command zone this game.";

/// P0 casts Commander's Insight with X = 2 at `target`. P0's commander was cast
/// once from the command zone, P1's three times. Returns the hand sizes gained
/// by (P0, P1).
fn commanders_insight(target: PlayerId) -> (usize, usize) {
    use engine::types::mana::{ManaCostShard, ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let deck: Vec<String> = (0..10).map(|i| format!("Card {i}")).collect();
    let deck: Vec<&str> = deck.iter().map(String::as_str).collect();
    scenario.with_library_top(P0, &deck);
    scenario.with_library_top(P1, &deck);
    let own_commander = scenario.add_creature(P0, "Own Commander", 2, 2).id();
    let their_commander = scenario.add_creature(P1, "Their Commander", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Commander's Insight", false, COMMANDERS_INSIGHT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        for (commander, owner, casts) in [(own_commander, P0, 1), (their_commander, P1, 3)] {
            state.objects.get_mut(&commander).unwrap().is_commander = true;
            state.commander_cast_count.insert(commander, casts);
            state.commander_cast_owners.insert(commander, owner);
        }
        for color in [ManaType::Blue, ManaType::Colorless, ManaType::Colorless] {
            state.players[0].mana_pool.add(ManaUnit::new(
                color,
                engine::types::identifiers::ObjectId(0),
                false,
                vec![],
            ));
        }
    }
    let before = (
        runner.state().players[0].hand.len(),
        runner.state().players[1].hand.len(),
    );
    runner.cast(spell).x(2).target_player(target).resolve();
    let state = runner.state();
    (
        state.players[0].hand.len() + 1 - before.0,
        state.players[1].hand.len() - before.1,
    )
}

#[test]
fn commanders_insight_adds_the_target_players_commander_casts_to_x() {
    // P1 cast their commander three times: 2 + 3 cards.
    assert_eq!(commanders_insight(P1), (0, 5));
    // Control: P0 cast theirs once: 2 + 1 cards for P0, none for P1.
    assert_eq!(commanders_insight(P0), (3, 0));
}

// ---------------------------------------------------------------------------
// Keep N graveyard cards and exile the rest (CR 701.13a): Watchers of the Dead
// ---------------------------------------------------------------------------

const WATCHERS_OF_THE_DEAD: &str =
    "Exile this creature: Each opponent chooses two cards in their graveyard and exiles the rest.";

#[test]
fn watchers_of_the_dead_leaves_each_opponent_two_graveyard_cards() {
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let watchers = scenario
        .add_creature_from_oracle(P0, "Watchers of the Dead", 2, 2, WATCHERS_OF_THE_DEAD)
        .id();
    let own: Vec<_> = (0..3)
        .map(|i| {
            scenario
                .add_spell_to_graveyard(P0, &format!("Own {i}"), true)
                .id()
        })
        .collect();
    let p1_cards: Vec<_> = (0..4)
        .map(|i| {
            scenario
                .add_spell_to_graveyard(P1, &format!("P1 card {i}"), true)
                .id()
        })
        .collect();
    let p2_card = scenario.add_spell_to_graveyard(p2, "P2 card", true).id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: watchers,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            // CR 701.13a: each opponent picks from their own graveyard; P1
            // exiles two of four, P2 (one card) is never asked.
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!((player, count), (P1, 2));
                assert!(cards.iter().all(|c| p1_cards.contains(c)));
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![p1_cards[0], p1_cards[1]],
                    })
                    .expect("select");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    let in_zone = |ids: &[engine::types::identifiers::ObjectId], zone: Zone| {
        ids.iter()
            .filter(|id| state.objects[id].zone == zone)
            .count()
    };
    // P1 keeps two of four; P2 keeps its only card; the controller keeps all.
    assert_eq!(in_zone(&p1_cards, Zone::Graveyard), 2);
    assert_eq!(state.objects[&p1_cards[0]].zone, Zone::Exile);
    assert_eq!(state.objects[&p1_cards[1]].zone, Zone::Exile);
    assert_eq!(state.objects[&p2_card].zone, Zone::Graveyard);
    assert_eq!(in_zone(&own, Zone::Graveyard), 3);
}

// ---------------------------------------------------------------------------
// A count gate on the declared opponent and "the difference" (CR 608.2c):
// Waking the Trolls, chapter III
// ---------------------------------------------------------------------------

const WAKING_THE_TROLLS: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Destroy target land.\nII — Put target land card from a graveyard onto the battlefield under your control.\nIII — Choose target opponent. If they control fewer lands than you, create a number of 4/4 green Troll Warrior creature tokens with trample equal to the difference.";
const WAKING_THE_TROLLS_III: &str = "Choose target opponent. If they control fewer lands than you, create a number of 4/4 green Troll Warrior creature tokens with trample equal to the difference.";

/// P0 controls five lands, P1 `p1_lands` and P2 four. P0 casts chapter III's
/// text at `target`; returns how many Troll Warriors P0 then controls.
fn trolls_against(target: PlayerId, p1_lands: usize) -> usize {
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for (player, lands) in [(P0, 5), (P1, p1_lands), (p2, 4)] {
        for _ in 0..lands {
            scenario.add_basic_land(player, ManaColor::Green);
        }
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Waking the Trolls III", false, WAKING_THE_TROLLS_III)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_player(target).resolve();
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[*id];
            obj.name == "Troll Warrior" && obj.controller == P0
        })
        .count()
}

#[test]
fn waking_the_trolls_creates_the_land_difference_against_the_chosen_opponent() {
    let parsed = engine::parser::oracle::parse_oracle_text(
        WAKING_THE_TROLLS,
        "Waking the Trolls",
        &[],
        &["Enchantment".to_string()],
        &["Saga".to_string()],
    );
    assert!(
        !format!("{parsed:?}").contains("Unimplemented"),
        "the Saga parses whole"
    );
    // 5 lands against 2: three Trolls; against 4: one (the target, not the
    // other opponent, is counted).
    assert_eq!(trolls_against(P1, 2), 3);
    assert_eq!(trolls_against(PlayerId(2), 2), 1);
    // Control: a target with more lands than you gets no Trolls.
    assert_eq!(trolls_against(P1, 7), 0);
}
