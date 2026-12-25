//! Cobertura da faixa C (mec38).
//!
//! - Thought Lash: "When a player doesn't pay this enchantment's cumulative
//!   upkeep, that player exiles all cards from their library." Recusar a
//!   manutenção cumulativa (CR 702.24a) dispara o gatilho antes do sacrifício
//!   que ela causa (CR 603.10 + CR 608.2c); pagar não dispara.
//! - Cuombajj Witches: "deals 1 damage to any target and 1 damage to any
//!   target of an opponent's choice" — o segundo alvo é anunciado por um
//!   oponente (CR 601.2c + CR 115.1).
//! - Karplusan Minotaur (só os gatilhos): "Whenever you lose a coin flip, …
//!   deals 1 damage to any target of an opponent's choice" — o alvo do gatilho
//!   é anunciado por um oponente (CR 603.3d + CR 601.2c). A carta segue
//!   bloqueada: pagar "Flip a coin" como custo de manutenção cumulativa exige
//!   retomar um pagamento suspenso pela escolha do Krark's Thumb (CR 614.1a).
//! - Sheltering Ancient: "Cumulative upkeep—Put a +1/+1 counter on a creature
//!   an opponent controls." Cada marcador de idade pede uma escolha separada
//!   (CR 702.24a); a mesma criatura pode ser escolhida de novo, e sem nenhuma
//!   criatura de oponente o custo não pode ser pago (CR 118.3).
//! - Herald of Leshrac: "Cumulative upkeep—Gain control of a land you don't
//!   control." Um terreno diferente por marcador; com terrenos de menos o
//!   pagamento inteiro é impossível (CR 601.2h). Ao sair do campo de batalha,
//!   cada terreno volta ao dono: o "you" do filtro é o controlador do Herald
//!   (CR 109.5).
//! - Anurid Scavenger: "sacrifice this creature unless you put a card from your
//!   graveyard on the bottom of your library" — o custo escolhe uma carta do
//!   próprio cemitério (CR 118.12 + CR 118.3); sem nenhuma, é sacrificada.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{
    CastPaymentMode, GameRng, GameState, PayCostKind, RandomDraw, WaitingFor,
};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use rand::Rng;

fn life(state: &GameState, player: PlayerId) -> i32 {
    state.players.iter().find(|p| p.id == player).unwrap().life
}

// Verbatim Oracle text (Scryfall).
const THOUGHT_LASH: &str = "Cumulative upkeep\u{2014}Exile the top card of your library. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhen a player doesn't pay this enchantment's cumulative upkeep, that player exiles all cards from their library.\nExile the top card of your library: Prevent the next 1 damage that would be dealt to you this turn.";

/// Thought Lash under P0 with one age counter already on it, both libraries
/// seeded, paused at its cumulative upkeep prompt: the trigger added the
/// second age counter, so the cost is "exile the top two cards".
fn thought_lash_at_upkeep_prompt() -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new_n_player(2, 37);
    sc.at_phase(Phase::Untap);
    sc.with_library_top(P0, &["Lash A", "Lash B", "Lash C", "Lash D", "Lash E"]);
    sc.with_library_top(P1, &["Other A", "Other B", "Other C", "Other D", "Other E"]);
    let lash = sc
        .add_enchantment_from_oracle(P0, "Thought Lash", THOUGHT_LASH)
        .id();
    sc.with_counter(lash, CounterType::Age, 1);
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.resolve_top();
    assert_eq!(
        runner.state().objects[&lash]
            .counters
            .get(&CounterType::Age)
            .copied(),
        Some(2),
        "reach: the upkeep trigger adds the second age counter"
    );
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { player, .. } if player == P0
        ),
        "reach: P0 is asked to pay the cumulative upkeep; got {:?}",
        runner.state().waiting_for
    );
    (runner, lash)
}

fn library_len(state: &GameState, player: PlayerId) -> usize {
    state
        .players
        .iter()
        .find(|p| p.id == player)
        .unwrap()
        .library
        .len()
}

#[test]
fn thought_lash_unpaid_upkeep_exiles_that_players_library() {
    let (mut runner, lash) = thought_lash_at_upkeep_prompt();
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();

    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("declining the cumulative upkeep is legal");
    runner.advance_until_stack_empty();

    assert_eq!(
        runner.state().objects[&lash].zone,
        Zone::Graveyard,
        "CR 702.24a: unpaid, Thought Lash is sacrificed"
    );
    assert_eq!(
        library_len(runner.state(), P0),
        0,
        "P0 exiles their whole library"
    );
    assert!(
        library
            .iter()
            .all(|id| runner.state().objects[id].zone == Zone::Exile),
        "every card of P0's library is exiled"
    );
    assert_eq!(
        library_len(runner.state(), P1),
        5,
        "the other library is untouched"
    );
}

#[test]
fn thought_lash_paid_upkeep_keeps_the_library() {
    let (mut runner, lash) = thought_lash_at_upkeep_prompt();
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();

    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("paying the cumulative upkeep is legal");
    runner.advance_until_stack_empty();

    assert_eq!(
        runner.state().objects[&lash].zone,
        Zone::Battlefield,
        "paid, Thought Lash stays"
    );
    assert_eq!(
        library_len(runner.state(), P0),
        3,
        "only the two cards paid for the two age counters left the library"
    );
    assert!(
        library[..2]
            .iter()
            .all(|id| runner.state().objects[id].zone == Zone::Exile),
        "the paid cost exiled the top two cards"
    );
    assert_eq!(library_len(runner.state(), P1), 5);
}

const CUOMBAJJ_WITCHES: &str = "{T}: This creature deals 1 damage to any target and 1 damage to any target of an opponent's choice.";

fn announcer(state: &GameState) -> PlayerId {
    match &state.waiting_for {
        WaitingFor::TargetSelection { player, .. }
        | WaitingFor::TriggerTargetSelection { player, .. } => *player,
        other => panic!("expected a target prompt, got {other:?}"),
    }
}

fn choose(runner: &mut GameRunner, target: TargetRef) {
    runner
        .act(GameAction::ChooseTarget {
            target: Some(target),
        })
        .expect("legal target");
}

fn damage_on(state: &GameState, id: ObjectId) -> u32 {
    state.objects[&id].damage_marked
}

/// CR 601.2c + CR 115.1: Cuombajj Witches' controller announces the first
/// "any target", an opponent announces the second; both are targets of the
/// controller's ability.
#[test]
fn cuombajj_witches_second_target_is_announced_by_an_opponent() {
    let mut sc = GameScenario::new_n_player(2, 37);
    sc.at_phase(Phase::PreCombatMain);
    let witches = sc
        .add_creature_from_oracle(P0, "Cuombajj Witches", 1, 3, CUOMBAJJ_WITCHES)
        .id();
    let own_bear = sc.add_creature(P0, "Own Bear", 2, 2).id();
    let mut runner = sc.build();

    runner
        .act(GameAction::ActivateAbility {
            source_id: witches,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the Witches can tap");
    assert_eq!(
        announcer(runner.state()),
        P0,
        "the controller announces the first target"
    );
    choose(&mut runner, TargetRef::Player(P1));
    assert_eq!(
        announcer(runner.state()),
        P1,
        "the opponent announces the target of their choice"
    );
    choose(&mut runner, TargetRef::Object(own_bear));
    runner.advance_until_stack_empty();

    assert_eq!(
        life(runner.state(), P1),
        19,
        "the controller's target took 1"
    );
    assert_eq!(
        damage_on(runner.state(), own_bear),
        1,
        "the opponent aimed the second damage at the controller's creature"
    );
}

const KARPLUSAN_MINOTAUR: &str = "Cumulative upkeep\u{2014}Flip a coin. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhenever you win a coin flip, this creature deals 1 damage to any target.\nWhenever you lose a coin flip, this creature deals 1 damage to any target of an opponent's choice.";

/// Pin the next coin flips' outcomes by reseeding the game RNG.
fn pin_coin_flips(runner: &mut GameRunner, outcomes: &[bool]) {
    let seed = (0..100_000)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            outcomes
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("a seed gives the requested coin flips");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
}

/// P0 controls Karplusan Minotaur and a free "Flip a coin." sorcery; P1 has a
/// creature to aim at. The flip is pinned to `won`.
fn karplusan_flip(won: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(2, 37);
    sc.at_phase(Phase::PreCombatMain);
    let minotaur = sc
        .add_creature_from_oracle(P0, "Karplusan Minotaur", 3, 3, KARPLUSAN_MINOTAUR)
        .id();
    let opp_bear = sc.add_creature(P1, "Opp Bear", 2, 2).id();
    let flip = sc
        .add_spell_to_hand_from_oracle(P0, "Probe Flip", false, "Flip a coin.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    pin_coin_flips(&mut runner, &[won]);
    let card_id = runner.state().objects[&flip].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: flip,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the free sorcery casts");
    // Both players pass: the sorcery resolves, the flip triggers Karplusan.
    for _ in 0..4 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(runner.state().objects[&minotaur].zone, Zone::Battlefield);
    (runner, opp_bear, flip)
}

/// CR 603.3d: a won flip — Karplusan's controller announces the
/// damage target.
#[test]
fn karplusan_minotaur_won_flip_controller_aims() {
    let (mut runner, opp_bear, _) = karplusan_flip(true);
    assert_eq!(announcer(runner.state()), P0);
    choose(&mut runner, TargetRef::Object(opp_bear));
    runner.advance_until_stack_empty();
    assert_eq!(damage_on(runner.state(), opp_bear), 1);
    assert_eq!(life(runner.state(), P0), 20);
}

/// CR 603.3d + CR 601.2c: a lost flip — an opponent announces the target of
/// the damage Karplusan deals.
#[test]
fn karplusan_minotaur_lost_flip_opponent_aims() {
    let (mut runner, opp_bear, _) = karplusan_flip(false);
    assert_eq!(
        announcer(runner.state()),
        P1,
        "the opponent chooses the target of the lost-flip damage"
    );
    choose(&mut runner, TargetRef::Player(P0));
    runner.advance_until_stack_empty();
    assert_eq!(life(runner.state(), P0), 19, "the opponent aimed it at P0");
    assert_eq!(damage_on(runner.state(), opp_bear), 0);
}

// Verbatim Oracle text (Scryfall).
const SHELTERING_ANCIENT: &str = "Trample\nCumulative upkeep\u{2014}Put a +1/+1 counter on a creature an opponent controls. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)";
const HERALD_OF_LESHRAC: &str = "Flying\nCumulative upkeep\u{2014}Gain control of a land you don't control. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nThis creature gets +1/+1 for each land you control but don't own.\nWhen this creature leaves the battlefield, each player gains control of each land they own that you control.";

/// `card` under P0 with one age counter already on it, paused at its
/// cumulative upkeep prompt: the trigger added the second age counter, so the
/// cost is paid twice. `opponent` sets up P1's board first.
fn cumulative_upkeep_prompt(
    name: &str,
    oracle: &str,
    power: i32,
    toughness: i32,
    opponent: impl FnOnce(&mut GameScenario) -> Vec<ObjectId>,
) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(2, 38);
    sc.at_phase(Phase::Untap);
    sc.with_library_top(P0, &["Own A", "Own B", "Own C"]);
    sc.with_library_top(P1, &["Other A", "Other B", "Other C"]);
    let theirs = opponent(&mut sc);
    let card = sc
        .add_creature_from_oracle(P0, name, power, toughness, oracle)
        .id();
    sc.with_counter(card, CounterType::Age, 1);
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.resolve_top();
    assert_eq!(
        runner.state().objects[&card]
            .counters
            .get(&CounterType::Age)
            .copied(),
        Some(2),
        "reach: the upkeep trigger adds the second age counter"
    );
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { player, .. } if player == P0
        ),
        "reach: P0 is asked to pay the cumulative upkeep; got {:?}",
        runner.state().waiting_for
    );
    (runner, card, theirs)
}

/// The objects the open chosen-object cost prompt offers, and how many were
/// already chosen, for a two-leg payment.
fn effect_cost_prompt(state: &GameState) -> (Vec<ObjectId>, usize) {
    effect_cost_prompt_of(state, 2)
}

/// The objects P0's open chosen-object cost prompt offers for a `legs`-leg
/// payment, and how many were already chosen.
fn effect_cost_prompt_of(state: &GameState, expected_legs: u32) -> (Vec<ObjectId>, usize) {
    match &state.waiting_for {
        WaitingFor::PayCost {
            player,
            kind: PayCostKind::EffectOnChosen { chosen, legs, .. },
            choices,
            count: 1,
            ..
        } if *player == P0 && *legs == expected_legs => (choices.clone(), chosen.len()),
        other => panic!("expected P0's chosen-object cost prompt, got {other:?}"),
    }
}

fn plus_counters(state: &GameState, id: ObjectId) -> u32 {
    state.objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 702.24a + CR 115.10a: two age counters, two choices — the same hexproof
/// creature may be chosen both times (it is described, not targeted), and the
/// counters land only once both choices are made.
#[test]
fn sheltering_ancient_pays_by_choosing_an_opponents_creature_each_time() {
    let (mut runner, ancient, theirs) =
        cumulative_upkeep_prompt("Sheltering Ancient", SHELTERING_ANCIENT, 5, 5, |sc| {
            let bear = sc
                .add_creature(P1, "Hexproof Bear", 2, 2)
                .with_keyword(Keyword::Hexproof)
                .id();
            let elf = sc.add_creature(P1, "Other Elf", 1, 1).id();
            vec![bear, elf]
        });
    let (bear, elf) = (theirs[0], theirs[1]);
    let own = runner.state().objects[&ancient].controller;
    assert_eq!(own, P0);

    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("P1 controls a creature, so the cost can be paid");
    let (options, done) = effect_cost_prompt(runner.state());
    assert_eq!(done, 0);
    assert!(options.contains(&bear) && options.contains(&elf));
    assert!(
        !options.contains(&ancient),
        "only creatures an opponent controls are offered"
    );
    runner
        .act(GameAction::SelectCards { cards: vec![bear] })
        .expect("first choice");
    assert_eq!(
        plus_counters(runner.state(), bear),
        0,
        "CR 702.24a: nothing is paid before every choice is made"
    );
    let (options, done) = effect_cost_prompt(runner.state());
    assert_eq!(done, 1);
    assert!(
        options.contains(&bear),
        "the same creature may be chosen again"
    );
    runner
        .act(GameAction::SelectCards { cards: vec![bear] })
        .expect("second choice");
    runner.advance_until_stack_empty();

    assert_eq!(plus_counters(runner.state(), bear), 2);
    assert_eq!(plus_counters(runner.state(), elf), 0);
    assert_eq!(
        runner.state().objects[&ancient].zone,
        Zone::Battlefield,
        "paid, Sheltering Ancient stays"
    );
}

/// `card` under P0 with one age counter, run through its upkeep when the
/// two-leg payment can't be made: CR 118.3, P0 is never asked to pay.
fn unpayable_cumulative_upkeep(
    name: &str,
    oracle: &str,
    opponent: impl FnOnce(&mut GameScenario) -> Vec<ObjectId>,
) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(2, 38);
    sc.at_phase(Phase::Untap);
    sc.with_library_top(P0, &["Own A", "Own B", "Own C"]);
    sc.with_library_top(P1, &["Other A", "Other B", "Other C"]);
    let theirs = opponent(&mut sc);
    let card = sc.add_creature_from_oracle(P0, name, 2, 4, oracle).id();
    sc.with_counter(card, CounterType::Age, 1);
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.resolve_top();
    runner.advance_until_stack_empty();
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { .. } | WaitingFor::PayCost { .. }
        ),
        "no payment is offered; got {:?}",
        runner.state().waiting_for
    );
    (runner, card, theirs)
}

/// Control: with no creature an opponent controls the cost can't be paid, so
/// Sheltering Ancient is sacrificed.
#[test]
fn sheltering_ancient_without_an_opponents_creature_is_sacrificed() {
    let (runner, ancient, _) =
        unpayable_cumulative_upkeep("Sheltering Ancient", SHELTERING_ANCIENT, |_| Vec::new());
    assert_eq!(runner.state().objects[&ancient].zone, Zone::Graveyard);
}

/// CR 702.24a: with one age counter the cost is a single choice — the leaf
/// cost is offered and paid like the repeated one.
#[test]
fn sheltering_ancient_with_one_age_counter_pays_one_counter() {
    let mut sc = GameScenario::new_n_player(2, 38);
    sc.at_phase(Phase::Untap);
    sc.with_library_top(P0, &["Own A", "Own B", "Own C"]);
    sc.with_library_top(P1, &["Other A", "Other B", "Other C"]);
    let bear = sc.add_creature(P1, "Bear", 2, 2).id();
    let ancient = sc
        .add_creature_from_oracle(P0, "Sheltering Ancient", 5, 5, SHELTERING_ANCIENT)
        .id();
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.resolve_top();
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("one age counter: one counter to put");
    let (options, done) = effect_cost_prompt_of(runner.state(), 1);
    assert_eq!((options, done), (vec![bear], 0));
    runner
        .act(GameAction::SelectCards { cards: vec![bear] })
        .expect("the only choice");
    runner.advance_until_stack_empty();
    assert_eq!(plus_counters(runner.state(), bear), 1);
    assert_eq!(runner.state().objects[&ancient].zone, Zone::Battlefield);
}

/// CR 702.24a: Herald gains control of a different land for each age counter —
/// a land it already took is no longer "a land you don't control" — and gets
/// +1/+1 for each land P0 controls but doesn't own.
#[test]
fn herald_of_leshrac_takes_a_different_land_for_each_age_counter() {
    let (mut runner, herald, lands) =
        cumulative_upkeep_prompt("Herald of Leshrac", HERALD_OF_LESHRAC, 2, 4, |sc| {
            let mut ids: Vec<ObjectId> = ["Forest A", "Forest B", "Forest C"]
                .into_iter()
                .map(|name| sc.add_land(P1, name).id())
                .collect();
            ids.push(
                sc.add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
                    .id(),
            );
            ids
        });
    let murder = lands[3];
    let lands = &lands[..3];

    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("P1 controls three lands");
    let (options, _) = effect_cost_prompt(runner.state());
    assert_eq!(options.len(), 3);
    runner
        .act(GameAction::SelectCards {
            cards: vec![lands[0]],
        })
        .expect("first land");
    let (options, done) = effect_cost_prompt(runner.state());
    assert_eq!(done, 1);
    assert!(
        !options.contains(&lands[0]),
        "the land already chosen would be one P0 controls"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![lands[1]],
        })
        .expect("second land");
    runner.advance_until_stack_empty();

    let state = runner.state();
    assert_eq!(state.objects[&lands[0]].controller, P0);
    assert_eq!(state.objects[&lands[1]].controller, P0);
    assert_eq!(state.objects[&lands[2]].controller, P1);
    assert_eq!(state.objects[&herald].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&herald].power,
        Some(4),
        "+1/+1 for each of the two lands P0 controls but doesn't own"
    );

    // Its leaves trigger hands each land back to the player who owns it.
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
        "reach: P0 holds priority in their upkeep; got {:?}",
        runner.state().waiting_for
    );
    runner.cast(murder).target_objects(&[herald]).commit();
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert_eq!(state.objects[&herald].zone, Zone::Graveyard);
    assert!(
        lands
            .iter()
            .all(|land| state.objects[land].controller == P1),
        "each land returns to its owner"
    );
}

/// Control: two age counters but only one land P0 doesn't control — the full
/// payment can't be made (CR 601.2h: partial payments aren't allowed), so
/// Herald is sacrificed and the land stays with P1.
#[test]
fn herald_of_leshrac_with_too_few_lands_is_sacrificed() {
    let (runner, herald, lands) =
        unpayable_cumulative_upkeep("Herald of Leshrac", HERALD_OF_LESHRAC, |sc| {
            vec![sc.add_land(P1, "Lonely Forest").id()]
        });
    assert_eq!(runner.state().objects[&herald].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&lands[0]].controller, P1);
}

// Verbatim Oracle text (Scryfall).
const ANURID_SCAVENGER: &str = "Protection from black\nAt the beginning of your upkeep, sacrifice this creature unless you put a card from your graveyard on the bottom of your library.";

/// Anurid Scavenger under P0, run to its upkeep trigger's unless prompt.
/// `graveyards` fills the graveyards first and returns what it made.
fn anurid_at_upkeep(
    graveyards: impl FnOnce(&mut GameScenario) -> Vec<ObjectId>,
) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(2, 38);
    sc.at_phase(Phase::Untap);
    sc.with_library_top(P0, &["Own A", "Own B", "Own C"]);
    sc.with_library_top(P1, &["Other A", "Other B", "Other C"]);
    let cards = graveyards(&mut sc);
    let anurid = sc
        .add_creature_from_oracle(P0, "Anurid Scavenger", 3, 3, ANURID_SCAVENGER)
        .id();
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.resolve_top();
    (runner, anurid, cards)
}

/// CR 118.12 + CR 118.3: paying the unless cost puts a chosen card from P0's
/// own graveyard on the bottom of P0's library; cards in another player's
/// graveyard are not "a card from your graveyard".
#[test]
fn anurid_scavenger_pays_with_a_card_from_its_controllers_graveyard() {
    let (mut runner, anurid, cards) = anurid_at_upkeep(|sc| {
        vec![
            sc.add_creature_to_graveyard(P0, "Dead Bear", 2, 2).id(),
            sc.add_creature_to_graveyard(P1, "Their Dead Elf", 1, 1)
                .id(),
        ]
    });
    let (mine, theirs) = (cards[0], cards[1]);
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { player, .. } if player == P0
        ),
        "reach: P0 is asked to pay; got {:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("P0's graveyard holds a card");
    let (options, _) = effect_cost_prompt_of(runner.state(), 1);
    assert_eq!(options, vec![mine], "only P0's own graveyard is offered");
    runner
        .act(GameAction::SelectCards { cards: vec![mine] })
        .expect("choose the card");
    runner.advance_until_stack_empty();

    let state = runner.state();
    assert_eq!(state.objects[&anurid].zone, Zone::Battlefield);
    assert_eq!(state.players[0].library.back(), Some(&mine));
    assert_eq!(state.objects[&theirs].zone, Zone::Graveyard);
}

/// Control: with P0's graveyard empty (only an opponent's card in a
/// graveyard) the cost can't be paid, so Anurid Scavenger is sacrificed.
#[test]
fn anurid_scavenger_with_an_empty_graveyard_is_sacrificed() {
    let (mut runner, anurid, cards) = anurid_at_upkeep(|sc| {
        vec![sc
            .add_creature_to_graveyard(P1, "Their Dead Elf", 1, 1)
            .id()]
    });
    runner.advance_until_stack_empty();
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { .. } | WaitingFor::PayCost { .. }
        ),
        "no payment is offered; got {:?}",
        runner.state().waiting_for
    );
    assert_eq!(runner.state().objects[&anurid].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&cards[0]].zone, Zone::Graveyard);
}
