//! Cobertura do motor, bloco mec6 (sessão manual de 19/12/2026): cartas
//! pesadas que ficaram bloqueadas. Cada correção tem um teste que joga a carta
//! e um caso de controle. Os lances de moeda usam o RNG semeado do jogo, fixado
//! depois que a mágica está na pilha.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{GameRng, RandomDraw, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use rand::Rng;

// ── Fiery Gambit ────────────────────────────────────────────────────────────

const FIERY_GAMBIT: &str = "Flip a coin until you lose a flip or choose to stop flipping. If you lose a flip, Fiery Gambit has no effect. If you win one or more flips, Fiery Gambit deals 3 damage to target creature. If you win two or more flips, Fiery Gambit deals 6 damage to each opponent. If you win three or more flips, draw nine cards and untap all lands you control.";

const W: bool = true;
const L: bool = false;

/// Fixa os próximos `outcomes.len()` lances de moeda.
fn pin(runner: &mut GameRunner, outcomes: &[bool]) {
    let seed = (0..100_000u64)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            outcomes
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("uma semente com a sequência pedida");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
}

struct GambitResult {
    flips: Vec<bool>,
    continue_prompts: usize,
    creature_in_play: bool,
    p1_life: i32,
    p0_hand: usize,
    lands_tapped: usize,
}

/// Conjura Fiery Gambit mirando a criatura de P1, fixa `outcomes` e responde a
/// cada "continuar lançando?" com sim até `stop_after_wins` vitórias.
fn play_gambit(outcomes: &[bool], stop_after_wins: usize) -> GambitResult {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let library: Vec<&str> = vec!["Island"; 12];
    s.with_library_top(P0, &library);
    s.with_library_top(P1, &library);
    let gambit = s
        .add_spell_to_hand_from_oracle(P0, "Fiery Gambit", false, FIERY_GAMBIT)
        .id();
    let creature = s.add_creature(P1, "Hill Giant", 3, 3).id();
    let lands = [
        s.add_basic_land(P0, ManaColor::Red),
        s.add_basic_land(P0, ManaColor::Red),
    ];
    let mut runner = s.build();
    for land in lands {
        runner.state_mut().objects.get_mut(&land).unwrap().tapped = true;
    }
    let card_id = runner.state().objects[&gambit].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: gambit,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("Fiery Gambit é conjurada");
    let hand_after_cast = runner.state().players[0].hand.len();
    let mut pinned = false;
    let mut flips = Vec::new();
    let mut continue_prompts = 0;
    for _ in 0..80 {
        let state = runner.state();
        let waiting = state.waiting_for.clone();
        if !pinned && !state.stack.is_empty() {
            pin(&mut runner, outcomes);
            pinned = true;
            continue;
        }
        let action = match waiting {
            WaitingFor::GameOver { .. } => break,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::CoinFlipContinueChoice {
                player,
                wins_so_far,
                ..
            } => {
                assert_eq!(player, P0, "quem lança escolhe se continua");
                continue_prompts += 1;
                GameAction::DecideOptionalEffect {
                    accept: (wins_so_far as usize) < stop_after_wins,
                }
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                actions
                    .iter()
                    .find(|a| {
                        matches!(a, GameAction::ChooseTarget { target: Some(TargetRef::Object(o)) } if *o == creature)
                            || matches!(a, GameAction::SelectTargets { targets } if targets == &vec![TargetRef::Object(creature)])
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .unwrap_or_else(|| panic!("sem ação legal em {waiting:?}"))
            }
        };
        let result = runner.act(action).expect("a ação é aceita");
        for event in result.events {
            if let GameEvent::CoinFlipped { won, .. } = event {
                flips.push(won);
            }
        }
    }
    assert!(pinned, "a mágica chegou à pilha");
    let state = runner.state();
    GambitResult {
        flips,
        continue_prompts,
        creature_in_play: state
            .objects
            .get(&creature)
            .is_some_and(|o| o.zone == Zone::Battlefield),
        p1_life: state.players[1].life,
        p0_hand: state.players[0].hand.len() - hand_after_cast,
        lands_tapped: lands
            .iter()
            .filter(|land| state.objects[land].tapped)
            .count(),
    }
}

#[test]
fn fiery_gambit_stopping_after_one_win_deals_three_to_the_creature() {
    let r = play_gambit(&[W, W, W], 1);
    assert_eq!(r.flips, vec![W], "parou depois do primeiro lance");
    assert_eq!(r.continue_prompts, 1);
    assert!(!r.creature_in_play, "3 de dano na criatura 3/3");
    assert_eq!(r.p1_life, 20, "uma vitória não causa dano ao oponente");
    assert_eq!(r.p0_hand, 0);
    assert_eq!(r.lands_tapped, 2);
}

#[test]
fn fiery_gambit_three_wins_deals_damage_draws_nine_and_untaps_lands() {
    let r = play_gambit(&[W, W, W, W], 3);
    assert_eq!(r.flips, vec![W, W, W]);
    assert_eq!(r.continue_prompts, 3, "uma escolha depois de cada vitória");
    assert!(!r.creature_in_play);
    assert_eq!(r.p1_life, 14, "6 de dano em cada oponente");
    assert_eq!(r.p0_hand, 9, "compra nove cards");
    assert_eq!(r.lands_tapped, 0, "desvira todos os terrenos");
}

#[test]
fn fiery_gambit_two_wins_hits_the_creature_and_the_opponent_only() {
    let r = play_gambit(&[W, W, W], 2);
    assert_eq!(r.flips, vec![W, W]);
    assert!(!r.creature_in_play);
    assert_eq!(r.p1_life, 14);
    assert_eq!(r.p0_hand, 0, "duas vitórias não compram");
    assert_eq!(r.lands_tapped, 2);
}

#[test]
fn fiery_gambit_losing_a_flip_after_wins_has_no_effect() {
    let r = play_gambit(&[W, W, L], 5);
    assert_eq!(
        r.flips,
        vec![W, W, L],
        "o lance perdido encerra a sequência"
    );
    assert_eq!(r.continue_prompts, 2);
    assert!(r.creature_in_play, "perder um lance anula a mágica");
    assert_eq!(r.p1_life, 20);
    assert_eq!(r.p0_hand, 0);
    assert_eq!(r.lands_tapped, 2);
}

#[test]
fn fiery_gambit_losing_the_first_flip_offers_no_choice_and_does_nothing() {
    let r = play_gambit(&[L], 5);
    assert_eq!(r.flips, vec![L]);
    assert_eq!(r.continue_prompts, 0);
    assert!(r.creature_in_play);
    assert_eq!(r.p1_life, 20);
}

// ── Consuming Tide ──────────────────────────────────────────────────────────

const CONSUMING_TIDE: &str = "Each player chooses a nonland permanent they control. Return all nonland permanents not chosen this way to their owners' hands. Then you draw a card for each opponent who has more cards in their hand than you.";

struct TideBoard {
    runner: GameRunner,
    p0_keep: ObjectId,
    p0_other: ObjectId,
    p1_keep: ObjectId,
    p1_other: ObjectId,
    lands: Vec<ObjectId>,
}

/// P0 conjura Consuming Tide com duas criaturas de cada lado; P1 começa com
/// `p1_hand` cards na mão.
fn tide_board(p1_hand: usize) -> TideBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let library: Vec<&str> = vec!["Island"; 12];
    s.with_library_top(P0, &library);
    s.with_library_top(P1, &library);
    let tide = s
        .add_spell_to_hand_from_oracle(P0, "Consuming Tide", false, CONSUMING_TIDE)
        .id();
    let p0_keep = s.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let p0_other = s.add_creature(P0, "Hill Giant", 3, 3).id();
    let p1_keep = s.add_creature(P1, "Gray Ogre", 2, 2).id();
    let p1_other = s.add_creature(P1, "Craw Wurm", 6, 4).id();
    let lands = vec![
        s.add_basic_land(P0, ManaColor::Blue),
        s.add_basic_land(P1, ManaColor::Green),
    ];
    for _ in 0..p1_hand {
        s.add_card_to_hand(P1, "Island");
    }
    let mut runner = s.build();
    let card_id = runner.state().objects[&tide].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: tide,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("Consuming Tide é conjurada");
    TideBoard {
        runner,
        p0_keep,
        p0_other,
        p1_keep,
        p1_other,
        lands,
    }
}

/// Passa a prioridade até a primeira escolha de permanente (ou o fim).
fn tide_until_choice(runner: &mut GameRunner) {
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::ChooseFromZoneChoice { .. }
        ) || runner.state().stack.is_empty()
        {
            return;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("passa a prioridade");
    }
}

fn tide_pick(runner: &mut GameRunner, seat: PlayerId, keep: ObjectId) {
    let WaitingFor::ChooseFromZoneChoice { player, cards, .. } = &runner.state().waiting_for else {
        panic!(
            "esperava a escolha de {seat:?}, veio {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(*player, seat);
    assert!(cards.contains(&keep), "{keep:?} é escolhível");
    engine::game::engine::apply(
        runner.state_mut(),
        seat,
        GameAction::SelectCards { cards: vec![keep] },
    )
    .expect("a escolha é aceita");
}

#[test]
fn consuming_tide_returns_every_unchosen_nonland_permanent_and_draws_per_bigger_hand() {
    let mut board = tide_board(3);
    let runner = &mut board.runner;
    tide_until_choice(runner);
    tide_pick(runner, P0, board.p0_keep);
    tide_pick(runner, P1, board.p1_keep);
    let state = runner.state();
    assert!(state.stack.is_empty(), "{:?}", state.waiting_for);
    for kept in [board.p0_keep, board.p1_keep] {
        assert_eq!(state.objects[&kept].zone, Zone::Battlefield);
    }
    for land in &board.lands {
        assert_eq!(
            state.objects[land].zone,
            Zone::Battlefield,
            "terrenos ficam"
        );
    }
    for (bounced, owner) in [(board.p0_other, 0usize), (board.p1_other, 1)] {
        assert_eq!(state.objects[&bounced].zone, Zone::Hand);
        assert!(state.players[owner].hand.contains(&bounced));
    }
    // P0: Hill Giant voltou (1) e P1 tem 4 > 1: compra um card.
    assert_eq!(state.players[1].hand.len(), 4);
    assert_eq!(state.players[0].hand.len(), 2);
}

#[test]
fn consuming_tide_draws_nothing_when_no_opponent_has_more_cards() {
    let mut board = tide_board(0);
    let runner = &mut board.runner;
    tide_until_choice(runner);
    tide_pick(runner, P0, board.p0_keep);
    tide_pick(runner, P1, board.p1_keep);
    let state = runner.state();
    assert!(state.stack.is_empty());
    // Cada um recebe uma criatura de volta: 1 contra 1, ninguém tem mais.
    assert_eq!(state.players[0].hand.len(), 1);
    assert_eq!(state.players[1].hand.len(), 1);
    assert_eq!(state.objects[&board.p0_keep].zone, Zone::Battlefield);
    assert_eq!(state.objects[&board.p1_other].zone, Zone::Hand);
}

// ── Sunken Palace ───────────────────────────────────────────────────────────

const SUNKEN_PALACE: &str = "This land enters tapped.\n{T}: Add {U}.\n{1}{U}, {T}, Exile seven cards from your graveyard: Add {U}. When you spend this mana to cast a spell or activate an ability, copy that spell or ability. You may choose new targets for the copy. (Mana abilities can't be copied.)";

struct PalaceBoard {
    runner: GameRunner,
    palace: ObjectId,
    islands: Vec<ObjectId>,
    spell: ObjectId,
    scholar: ObjectId,
}

fn blue() -> engine::types::mana::ManaCost {
    engine::types::mana::ManaCost::Cost {
        shards: vec![engine::types::mana::ManaCostShard::Blue],
        generic: 0,
    }
}

/// P0 com Sunken Palace desvirado, três Ilhas, sete cards no cemitério, uma
/// mágica de {U} "Draw two cards." na mão e uma criatura com "{U}: Draw a card.".
fn palace_board() -> PalaceBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let library: Vec<&str> = vec!["Island"; 20];
    s.with_library_top(P0, &library);
    s.with_library_top(P1, &library);
    s.with_graveyard(P0, &["Island"; 7]);
    let palace = s
        .add_land_from_oracle(P0, "Sunken Palace", SUNKEN_PALACE)
        .id();
    let islands = vec![
        s.add_basic_land(P0, ManaColor::Blue),
        s.add_basic_land(P0, ManaColor::Blue),
        s.add_basic_land(P0, ManaColor::Blue),
    ];
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Twin Insight", false, "Draw two cards.")
        .with_mana_cost(blue())
        .id();
    let scholar = s
        .add_creature_from_oracle(P0, "Tome Scholar", 1, 1, "{U}: Draw a card.")
        .id();
    let mut runner = s.build();
    runner.state_mut().objects.get_mut(&palace).unwrap().tapped = false;
    PalaceBoard {
        runner,
        palace,
        islands,
        spell,
        scholar,
    }
}

/// Responde prompts com a primeira ação legal (pagamentos, escolha de cards
/// exilados, novos alvos) e passa a prioridade até a pilha esvaziar.
fn palace_settle(runner: &mut GameRunner) -> Vec<GameEvent> {
    let mut events = Vec::new();
    for _ in 0..80 {
        let waiting = runner.state().waiting_for.clone();
        let action = match waiting {
            WaitingFor::GameOver { .. } => break,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(runner.state())
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("sem ação legal em {other:?}")),
        };
        events.extend(runner.act(action).expect("a ação é aceita").events);
    }
    events
}

/// Ativa a segunda habilidade de mana do Sunken Palace ({1}{U}, {T}, exilar
/// sete cards do cemitério) e paga o custo; o {U} fica na reserva de P0.
fn palace_make_mana(board: &mut PalaceBoard) {
    board
        .runner
        .act(GameAction::ActivateAbility {
            source_id: board.palace,
            ability_index: 1,
            payment_mode: Default::default(),
        })
        .expect("a habilidade de mana do Sunken Palace é ativada");
    for _ in 0..20 {
        if matches!(
            board.runner.state().waiting_for,
            WaitingFor::Priority { .. }
        ) {
            break;
        }
        let action = engine::ai_support::legal_actions(board.runner.state())
            .first()
            .cloned()
            .expect("o pagamento oferece uma ação");
        board.runner.act(action).expect("o pagamento avança");
    }
    let p0 = &board.runner.state().players[0];
    assert_eq!(
        p0.mana_pool
            .count_color(engine::types::mana::ManaType::Blue),
        1,
        "a habilidade deixa um {{U}} na reserva"
    );
    assert_eq!(p0.graveyard.len(), 0, "os sete cards foram exilados");
}

fn hand(runner: &GameRunner) -> usize {
    runner.state().players[0].hand.len()
}

#[test]
fn sunken_palace_mana_spent_on_a_spell_copies_the_spell() {
    let mut board = palace_board();
    palace_make_mana(&mut board);
    let card_id = board.runner.state().objects[&board.spell].card_id;
    board
        .runner
        .act(GameAction::CastSpell {
            object_id: board.spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("a mágica é conjurada com o {U} do Sunken Palace");
    let before = hand(&board.runner);
    palace_settle(&mut board.runner);
    assert_eq!(
        hand(&board.runner),
        before + 4,
        "a mágica e a cópia compram dois cards cada"
    );
}

#[test]
fn sunken_palace_mana_spent_on_an_activated_ability_copies_the_ability() {
    let mut board = palace_board();
    palace_make_mana(&mut board);
    board
        .runner
        .act(GameAction::ActivateAbility {
            source_id: board.scholar,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("a habilidade da criatura é ativada com o {U} do Sunken Palace");
    let before = hand(&board.runner);
    palace_settle(&mut board.runner);
    assert_eq!(
        hand(&board.runner),
        before + 2,
        "a habilidade e a cópia compram um card cada"
    );
}

#[test]
fn sunken_palace_ordinary_mana_copies_nothing() {
    let mut board = palace_board();
    // Controle: o {U} da primeira habilidade do Sunken Palace não tem o gatilho.
    board
        .runner
        .act(GameAction::ActivateAbility {
            source_id: board.palace,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("a habilidade {T}: Add {U} é ativada");
    let card_id = board.runner.state().objects[&board.spell].card_id;
    board
        .runner
        .act(GameAction::CastSpell {
            object_id: board.spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("a mágica é conjurada");
    let before = hand(&board.runner);
    palace_settle(&mut board.runner);
    assert_eq!(hand(&board.runner), before + 2, "só a mágica compra");
    assert_eq!(
        board.runner.state().players[0].graveyard.len(),
        8,
        "o cemitério guarda os sete cards e a mágica"
    );
}

// ── Dynaheir, Invoker Adept ─────────────────────────────────────────────────

const DYNAHEIR: &str = "Haste\nYou may activate abilities of other creatures you control as though those creatures had haste.\n{T}: When you next activate an ability that isn't a mana ability this turn by spending four or more mana to activate it, copy that ability. You may choose new targets for the copy.";

struct DynaheirBoard {
    runner: GameRunner,
    dynaheir: ObjectId,
    big: ObjectId,
    small: ObjectId,
}

/// P0 com Dynaheir, uma criatura com "{4}: Draw a card.", outra com
/// "{3}: Draw a card." e sete Ilhas.
fn dynaheir_board() -> DynaheirBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let library: Vec<&str> = vec!["Island"; 20];
    s.with_library_top(P0, &library);
    s.with_library_top(P1, &library);
    let dynaheir = s
        .add_creature_from_oracle(P0, "Dynaheir, Invoker Adept", 3, 3, DYNAHEIR)
        .id();
    let big = s
        .add_creature_from_oracle(P0, "Deep Archivist", 1, 1, "{4}: Draw a card.")
        .id();
    let small = s
        .add_creature_from_oracle(P0, "Shallow Archivist", 1, 1, "{3}: Draw a card.")
        .id();
    for _ in 0..7 {
        s.add_basic_land(P0, ManaColor::Blue);
    }
    let runner = s.build();
    DynaheirBoard {
        runner,
        dynaheir,
        big,
        small,
    }
}

fn dynaheir_activate(runner: &mut GameRunner, source: ObjectId) -> usize {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("a habilidade é ativada");
    let before = hand(runner);
    palace_settle(runner);
    hand(runner) - before
}

fn dynaheir_tap(board: &mut DynaheirBoard) {
    let dynaheir = board.dynaheir;
    board
        .runner
        .act(GameAction::ActivateAbility {
            source_id: dynaheir,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("a habilidade {T} de Dynaheir é ativada");
    palace_settle(&mut board.runner);
    assert!(board.runner.state().objects[&dynaheir].tapped);
}

#[test]
fn dynaheir_copies_the_next_ability_paid_with_four_mana() {
    let mut board = dynaheir_board();
    dynaheir_tap(&mut board);
    let big = board.big;
    assert_eq!(
        dynaheir_activate(&mut board.runner, big),
        2,
        "a habilidade de {{4}} e a cópia compram um card cada"
    );
}

#[test]
fn dynaheir_skips_a_cheaper_activation_and_copies_only_once() {
    let mut board = dynaheir_board();
    dynaheir_tap(&mut board);
    let (small, big) = (board.small, board.big);
    assert_eq!(
        dynaheir_activate(&mut board.runner, small),
        1,
        "três manas não bastam: sem cópia"
    );
    // Restam quatro Ilhas: a próxima ativação de quatro manas é copiada.
    assert_eq!(
        dynaheir_activate(&mut board.runner, big),
        2,
        "o gatilho ainda espera a ativação de quatro manas"
    );
}

#[test]
fn dynaheir_without_its_ability_copies_nothing() {
    let mut board = dynaheir_board();
    let big = board.big;
    assert_eq!(
        dynaheir_activate(&mut board.runner, big),
        1,
        "sem ativar Dynaheir não há gatilho"
    );
}
