//! Cobertura do motor, sessão manual de 18/12/2026 (bloco cel1). Cada correção
//! tem um teste que joga a carta e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
}

fn give_mana(runner: &mut GameRunner, player: usize, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[player].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

fn hand_size(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

/// Passa a prioridade até a pilha esvaziar, respondendo às perguntas com a
/// primeira ação legal.
fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
}

/// CR 406.3: se `viewer` enxerga o nome de `object` na sua visão do estado.
fn seen_by(runner: &GameRunner, viewer: PlayerId, object: ObjectId) -> bool {
    use engine::game::visibility::{filter_state_for_viewer, HIDDEN_CARD_NAME};
    filter_state_for_viewer(runner.state(), viewer).objects[&object].name != HIDDEN_CARD_NAME
}

// ---------------------------------------------------------------------------
// Khorvath's Fury — "For each player, choose friend or foe. Each friend discards
// all cards from their hand, then draws that many cards plus one. Khorvath's Fury
// deals damage to each foe equal to the number of cards in their hand."
// ---------------------------------------------------------------------------

const KHORVATHS_FURY: &str = "For each player, choose friend or foe. Each friend discards all cards from their hand, then draws that many cards plus one. Khorvath's Fury deals damage to each foe equal to the number of cards in their hand.";

/// P0 (2 cartas na mão além da magia) e P1 (3 cartas). `p0_friend` diz quem é
/// o amigo; o outro é o inimigo. Devolve (mão P0, vida P0, mão P1, vida P1).
fn khorvaths_fury(p0_friend: bool) -> (usize, i32, usize, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5", "A6"]);
    s.with_library_top(P1, &["B1", "B2", "B3", "B4", "B5", "B6"]);
    s.add_card_to_hand(P0, "Mão P0 1");
    s.add_card_to_hand(P0, "Mão P0 2");
    s.add_card_to_hand(P1, "Mão P1 1");
    s.add_card_to_hand(P1, "Mão P1 2");
    s.add_card_to_hand(P1, "Mão P1 3");
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Khorvath's Fury", false, KHORVATHS_FURY)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { player, .. } => {
                let friend = (player == P0) == p0_friend;
                let choice = if friend { "friend" } else { "foe" };
                runner
                    .act(GameAction::ChooseOption {
                        choice: choice.to_string(),
                    })
                    .expect("rotula o jogador");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    (
        hand_size(&runner, P0),
        life(&runner, P0),
        hand_size(&runner, P1),
        life(&runner, P1),
    )
}

/// Battlebond (amigo ou inimigo): o amigo descarta a mão (2) e compra 3; o
/// inimigo leva dano igual às cartas na própria mão (3).
#[test]
fn khorvaths_fury_friend_refills_and_foe_takes_hand_size_damage() {
    assert_eq!(khorvaths_fury(true), (3, 20, 3, 17));
}

/// Controle: trocando os rótulos, o oponente descarta 3 e compra 4, e quem
/// conjurou leva 2 (a própria mão).
#[test]
fn khorvaths_fury_swapped_labels_swap_the_outcome() {
    assert_eq!(khorvaths_fury(false), (2, 18, 4, 20));
}

// ---------------------------------------------------------------------------
// Chaos Defiler — "Battle Cannon — When this creature enters or dies, for each
// opponent, choose a nonland permanent that player controls. Destroy one of them
// chosen at random."
// ---------------------------------------------------------------------------

const CHAOS_DEFILER: &str = "Trample\nBattle Cannon — When this creature enters or dies, for each opponent, choose a nonland permanent that player controls. Destroy one of them chosen at random.";

/// Três jogadores. P1 e P2 têm um "Alvo" e um "Resto" cada. Ao entrar, P0
/// escolhe o Alvo de cada oponente. Devolve (alvos destruídos, restos destruídos).
fn chaos_defiler_enters(seed: u64) -> (usize, usize) {
    const P2: PlayerId = PlayerId(2);
    let mut s = GameScenario::new_n_player(3, seed);
    s.at_phase(Phase::PreCombatMain);
    let alvos = [
        s.add_creature(P1, "Alvo de P1", 1, 1).id(),
        s.add_creature(P2, "Alvo de P2", 1, 1).id(),
    ];
    let restos = [
        s.add_creature(P1, "Resto de P1", 1, 1).id(),
        s.add_creature(P2, "Resto de P2", 1, 1).id(),
    ];
    let defiler = s
        .add_creature_to_hand_from_oracle(P0, "Chaos Defiler", 4, 4, CHAOS_DEFILER)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, defiler), "conjura");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                let pick = cards
                    .iter()
                    .copied()
                    .find(|id| alvos.contains(id))
                    .expect("o Alvo do oponente é escolhível");
                runner
                    .act(GameAction::SelectCards { cards: vec![pick] })
                    .expect("escolhe o Alvo");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            // A ordem em que os oponentes são percorridos não importa aqui.
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    let gone = |ids: &[ObjectId]| {
        ids.iter()
            .filter(|id| !runner.state().battlefield.contains(id))
            .count()
    };
    (gone(&alvos), gone(&restos))
}

/// CR 701.8a: das duas permanentes escolhidas, exatamente uma é destruída, ao
/// acaso; as não escolhidas ficam. Várias sementes cobrem os dois sorteios.
#[test]
fn chaos_defiler_destroys_exactly_one_chosen_permanent() {
    for seed in 0..6 {
        assert_eq!(chaos_defiler_enters(seed), (1, 0), "semente {seed}");
    }
}

/// Controle: o sorteio não é fixo — entre as sementes, cada oponente perde o
/// seu Alvo pelo menos uma vez.
#[test]
fn chaos_defiler_random_pick_varies_between_opponents() {
    const P2: PlayerId = PlayerId(2);
    let mut lost = std::collections::HashSet::new();
    for seed in 0..12 {
        let mut s = GameScenario::new_n_player(3, seed);
        s.at_phase(Phase::PreCombatMain);
        let a1 = s.add_creature(P1, "Alvo de P1", 1, 1).id();
        let a2 = s.add_creature(P2, "Alvo de P2", 1, 1).id();
        let defiler = s
            .add_creature_to_hand_from_oracle(P0, "Chaos Defiler", 4, 4, CHAOS_DEFILER)
            .with_mana_cost(free())
            .id();
        let mut runner = s.build();
        assert!(try_cast(&mut runner, defiler), "conjura");
        resolve_stack(&mut runner);
        for (who, id) in [(P1, a1), (P2, a2)] {
            if !runner.state().battlefield.contains(&id) {
                lost.insert(who);
            }
        }
    }
    assert_eq!(lost.len(), 2, "{lost:?}");
}

// ---------------------------------------------------------------------------
// Capricious Hellraiser — "When this creature enters, exile three cards at random
// from your graveyard. Choose a noncreature, nonland card from among them and
// copy it. You may cast the copy without paying its mana cost."
// ---------------------------------------------------------------------------

const CAPRICIOUS_HELLRAISER: &str = "This spell costs {3} less to cast if you have nine or more cards in your graveyard.\nFlying\nWhen this creature enters, exile three cards at random from your graveyard. Choose a noncreature, nonland card from among them and copy it. You may cast the copy without paying its mana cost.";

/// O cemitério de P0 tem exatamente três cartas (as três são exiladas): uma
/// criatura, um terreno e, com `with_sorcery`, uma mágica "Draw two cards." (no
/// lugar de outra criatura). Devolve (mão de P0, cartas de P0 no exílio).
fn capricious_hellraiser(with_sorcery: bool) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4"]);
    s.with_library_top(P1, &["B1", "B2", "B3", "B4"]);
    s.add_creature_to_graveyard(P0, "Criatura no cemitério", 2, 2);
    s.add_land_to_graveyard(P0, "Terreno no cemitério");
    if with_sorcery {
        s.add_spell_to_graveyard(P0, "Divinação", false)
            .from_oracle_text("Draw two cards.");
    } else {
        s.add_creature_to_graveyard(P0, "Outra criatura", 1, 1);
    }
    let hellraiser = s
        .add_creature_to_hand_from_oracle(P0, "Capricious Hellraiser", 4, 4, CAPRICIOUS_HELLRAISER)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, hellraiser), "conjura");
    resolve_stack(&mut runner);
    let exiled = runner
        .state()
        .exile
        .iter()
        .filter(|id| runner.state().objects[id].owner == P0)
        .count();
    (hand_size(&runner, P0), exiled)
}

/// CR 707.12: a única carta que não é criatura nem terreno entre as exiladas é
/// copiada e a cópia é conjurada de graça: P0 compra duas.
#[test]
fn capricious_hellraiser_casts_a_copy_of_the_exiled_spell() {
    assert_eq!(capricious_hellraiser(true), (2, 3));
}

/// Controle: sem mágica entre as exiladas, nada é copiado nem comprado.
#[test]
fn capricious_hellraiser_without_a_spell_copies_nothing() {
    assert_eq!(capricious_hellraiser(false), (0, 3));
}

// ---------------------------------------------------------------------------
// Pia's Revolution — "Whenever a nontoken artifact is put into your graveyard
// from the battlefield, return that card to your hand unless target opponent has
// this enchantment deal 3 damage to them."
// ---------------------------------------------------------------------------

const PIAS_REVOLUTION: &str = "Whenever a nontoken artifact is put into your graveyard from the battlefield, return that card to your hand unless target opponent has this enchantment deal 3 damage to them.";

/// P0 sacrifica um artefato com Pia's Revolution em jogo; o oponente alvo
/// (P1) aceita ou não levar 3 de dano. Devolve (artefato na mão de P0, vida de
/// P1).
fn pias_revolution(opponent_takes_damage: bool) -> (bool, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.add_enchantment_from_oracle(P0, "Pia's Revolution", PIAS_REVOLUTION);
    let relic = s
        .add_artifact_from_oracle(P0, "Relíquia", "Sacrifice this artifact: You gain 1 life.")
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: relic,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("sacrifica a Relíquia");
    let mut asked = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::UnlessPayment { .. } => {
                asked = true;
                runner
                    .act(GameAction::PayUnlessCost {
                        pay: opponent_takes_damage,
                    })
                    .expect("responde ao unless");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    assert!(asked, "o oponente alvo é perguntado");
    let in_hand = runner.state().players[0]
        .hand
        .iter()
        .any(|id| runner.state().objects[id].name == "Relíquia");
    (in_hand, life(&runner, P1))
}

/// CR 118.12a: o oponente recusa o dano, então a carta volta para a mão.
#[test]
fn pias_revolution_returns_the_artifact_when_the_opponent_declines() {
    assert_eq!(pias_revolution(false), (true, 20));
}

/// Controle: o oponente aceita os 3 de dano e o artefato fica no cemitério.
#[test]
fn pias_revolution_opponent_takes_three_to_keep_it_in_the_graveyard() {
    assert_eq!(pias_revolution(true), (false, 17));
}

// ---------------------------------------------------------------------------
// Shadow Kin — "At the beginning of your upkeep, each player mills three cards.
// You may exile a creature card from among the cards milled this way. If you
// do, this creature becomes a copy of that card, except it has this ability."
// ---------------------------------------------------------------------------

const SHADOW_KIN: &str = "Flash\nAt the beginning of your upkeep, each player mills three cards. You may exile a creature card from among the cards milled this way. If you do, this creature becomes a copy of that card, except it has this ability.";

/// Responde aos prompts preferindo a ação que nomeia `wanted` e aceitando os
/// "you may"; nos demais, a primeira ação legal.
fn drive_preferring(runner: &mut GameRunner, wanted: ObjectId) {
    let needle = format!("{wanted:?}");
    for _ in 0..80 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&needle))
                    .or_else(|| {
                        actions.iter().find(|a| {
                            matches!(a, GameAction::DecideOptionalEffect { accept: true })
                        })
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
}

/// O topo do grimório de P1 tem "Dragão" (criatura 5/5) quando `creature_milled`.
/// Devolve (nome do Shadow Kin, poder, Dragão no exílio, ainda tem o gatilho).
fn shadow_kin(creature_milled: bool) -> (String, i32, bool, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::Untap);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5"]);
    s.with_library_top(P1, &["B1", "B2", "B3", "B4"]);
    let dragon = if creature_milled {
        s.add_creature_to_library_top(P1, "Dragão", 5, 5).id()
    } else {
        s.add_card_to_library_top(P1, "B0")
    };
    let kin = s
        .add_creature_from_oracle(P0, "Shadow Kin", 3, 3, SHADOW_KIN)
        .id();
    let mut runner = s.build();
    runner.pass_both_players();
    drive_preferring(&mut runner, dragon);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let k = &runner.state().objects[&kin];
    let keeps_trigger = k
        .trigger_definitions
        .iter_all()
        .any(|e| e.definition.mode == engine::types::triggers::TriggerMode::Phase);
    (
        k.name.clone(),
        k.power.unwrap_or_default(),
        runner.state().objects[&dragon].zone == Zone::Exile,
        keeps_trigger,
    )
}

/// CR 701.17c + CR 707.9b: a criatura moída é exilada e o Shadow Kin vira cópia
/// dela, mantendo o gatilho de manutenção.
#[test]
fn shadow_kin_becomes_a_copy_of_the_exiled_milled_creature() {
    assert_eq!(shadow_kin(true), ("Dragão".to_string(), 5, true, true));
}

/// Controle: sem criatura entre as moídas, nada é exilado e ele segue igual.
#[test]
fn shadow_kin_without_a_milled_creature_stays_itself() {
    assert_eq!(
        shadow_kin(false),
        ("Shadow Kin".to_string(), 3, false, true)
    );
}

// ---------------------------------------------------------------------------
// The Three Seasons — "III — Choose three cards in each graveyard. Their owners
// shuffle those cards into their libraries."
// ---------------------------------------------------------------------------

const THE_THREE_SEASONS: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI \u{2014} Mill three cards.\nII \u{2014} Return up to two target snow permanent cards from your graveyard to your hand.\nIII \u{2014} Choose three cards in each graveyard. Their owners shuffle those cards into their libraries.";

/// Dispara o capítulo III com `mine`/`theirs` cartas nos cemitérios de P0/P1.
/// Devolve (cemitério P0, grimório P0, cemitério P1, grimório P1) ao final.
fn three_seasons_chapter_three(mine: usize, theirs: usize) -> (usize, usize, usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4"]);
    s.with_library_top(P1, &["B1", "B2", "B3", "B4"]);
    for i in 0..mine {
        s.add_land_to_graveyard(P0, &format!("Terreno P0 {i}"));
    }
    for i in 0..theirs {
        s.add_land_to_graveyard(P1, &format!("Terreno P1 {i}"));
    }
    let saga = s
        .add_creature(P0, "The Three Seasons", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(THE_THREE_SEASONS)
        .id();
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        state
            .objects
            .get_mut(&saga)
            .unwrap()
            .counters
            .insert(engine::types::counter::CounterType::Lore, 2);
        state.turn_number = 2;
        state.active_player = P0;
        state.phase = Phase::Upkeep;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    runner.advance_to_phase_collecting_events(Phase::PreCombatMain);
    drive_preferring(&mut runner, saga);
    let st = runner.state();
    (
        st.players[0].graveyard.len(),
        st.players[0].library.len(),
        st.players[1].graveyard.len(),
        st.players[1].library.len(),
    )
}

/// CR 101.4 + CR 701.24c: três cartas de cada cemitério voltam ao grimório do
/// dono; um cemitério com menos de três entrega todas.
#[test]
fn the_three_seasons_shuffles_three_cards_from_each_graveyard() {
    // O cemitério de P0 também recebe a saga sacrificada depois do III, e o
    // grimório de P0 perde a carta da etapa de compra (4 - 1 + 3).
    assert_eq!(three_seasons_chapter_three(5, 2), (3, 6, 0, 6));
}

/// Controle: cemitérios vazios do oponente não impedem a escolha nos demais, e
/// nada além das três escolhidas sai do cemitério de P0.
#[test]
fn the_three_seasons_moves_only_the_chosen_cards() {
    assert_eq!(three_seasons_chapter_three(4, 0), (2, 6, 0, 4));
}

// ---------------------------------------------------------------------------
// Drana, the Last Bloodchief — "Whenever Drana attacks, defending player
// chooses a nonlegendary creature card in your graveyard. You return that card
// to the battlefield with an additional +1/+1 counter on it. The creature is a
// Vampire in addition to its other types."
// ---------------------------------------------------------------------------

const DRANA: &str = "Flying\nWhenever Drana attacks, defending player chooses a nonlegendary creature card in your graveyard. You return that card to the battlefield with an additional +1/+1 counter on it. The creature is a Vampire in addition to its other types.";

/// Drana ataca P1. O cemitério de P0 tem uma lenda e, se `with_candidate`, um
/// "Zumbi" comum. Devolve (zona do Zumbi ou da lenda, marcadores +1/+1, é
/// Vampiro, quem escolheu).
fn drana(with_candidate: bool) -> (Zone, u32, bool, Vec<PlayerId>) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2"]);
    s.with_library_top(P1, &["B1", "B2"]);
    let legend = s
        .add_creature_to_graveyard(P0, "Lenda", 4, 4)
        .as_legendary()
        .id();
    let zombie = with_candidate.then(|| s.add_creature_to_graveyard(P0, "Zumbi", 2, 2).id());
    let drana = s
        .add_creature_from_oracle(P0, "Drana, the Last Bloodchief", 4, 2, DRANA)
        .id();
    let mut runner = s.build();
    {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&drana).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(drana, AttackTarget::Player(P1))])
        .expect("Drana ataca");
    let mut choosers = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            wf => {
                choosers.extend(wf.acting_player());
                let actions = engine::ai_support::legal_actions(runner.state());
                let action = actions.first().cloned().expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let watched = zombie.unwrap_or(legend);
    let obj = &runner.state().objects[&watched];
    (
        obj.zone,
        obj.counters
            .get(&engine::types::counter::CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        obj.card_types.subtypes.iter().any(|t| t == "Vampire"),
        choosers,
    )
}

/// CR 508.5 + CR 608.2d: o jogador defensor escolhe a carta; ela volta com um
/// marcador +1/+1 e vira Vampiro.
#[test]
fn drana_returns_the_defenders_pick_as_a_vampire_with_a_counter() {
    let (zone, counters, vampire, choosers) = drana(true);
    assert_eq!((zone, counters, vampire), (Zone::Battlefield, 1, true));
    assert_eq!(choosers, vec![P1]);
}

/// Controle: uma criatura lendária não é escolhível, então nada volta.
#[test]
fn drana_never_returns_a_legendary_creature() {
    let (zone, counters, vampire, _) = drana(false);
    assert_eq!((zone, counters, vampire), (Zone::Graveyard, 0, false));
}

// ---------------------------------------------------------------------------
// Chandra Ablaze — [−7]: Cast any number of red instant and/or sorcery cards
// from your graveyard without paying their mana costs.
// ---------------------------------------------------------------------------

const CHANDRA_ABLAZE: &str = "[+1]: Discard a card. If a red card is discarded this way, Chandra deals 4 damage to any target.\n[−2]: Each player discards their hand, then draws three cards.\n[−7]: Cast any number of red instant and/or sorcery cards from your graveyard without paying their mana costs.";

/// Ativa o −7 com uma mágica azul no cemitério e, se `with_red`, também um
/// instantâneo vermelho. Cada mágica compra uma carta; devolve quantas cartas
/// P0 ganhou na mão e a zona final da mágica azul.
fn chandra_ablaze_ultimate(with_red: bool) -> (usize, Zone) {
    use engine::types::mana::{ManaColor, ManaCostShard};
    let costly = |shard| ManaCost::Cost {
        shards: vec![shard, shard],
        generic: 2,
    };
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let chandra = s
        .add_planeswalker_from_oracle(P0, "Chandra Ablaze", "Chandra", 7, CHANDRA_ABLAZE)
        .id();
    if with_red {
        s.add_spell_to_graveyard(P0, "Faísca", true)
            .with_mana_cost(costly(ManaCostShard::Red))
            .with_color(vec![ManaColor::Red])
            .from_oracle_text("Draw a card.");
    }
    let blue = s
        .add_spell_to_graveyard(P0, "Estudo Azul", false)
        .with_mana_cost(costly(ManaCostShard::Blue))
        .with_color(vec![ManaColor::Blue])
        .from_oracle_text("Draw a card.")
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    let before = hand_size(&runner, P0);
    runner
        .act(GameAction::ActivateAbility {
            source_id: chandra,
            ability_index: 2,
            payment_mode: Default::default(),
        })
        .expect("ativa o −7");
    for _ in 0..80 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                // Prefere conjurar tudo o que for oferecido, inclusive a azul.
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{blue:?}")))
                    .or_else(|| {
                        actions
                            .iter()
                            .find(|a| format!("{a:?}").contains("selection: Some("))
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    (
        hand_size(&runner, P0) - before,
        runner.state().objects[&blue].zone,
    )
}

/// CR 105.2 + CR 118.9: o −7 conjura de graça o instantâneo vermelho do
/// cemitério (compra 1); a mágica azul não é elegível.
#[test]
fn chandra_ablaze_ultimate_casts_only_red_spells_for_free() {
    assert_eq!(chandra_ablaze_ultimate(true), (1, Zone::Graveyard));
}

/// Controle: só com a mágica azul no cemitério, nada é conjurado.
#[test]
fn chandra_ablaze_ultimate_ignores_non_red_cards() {
    assert_eq!(chandra_ablaze_ultimate(false), (0, Zone::Graveyard));
}

// ---------------------------------------------------------------------------
// Intellect Devourer — Body Thief: play lands and cast spells from among cards
// exiled with it, spending mana as though it were mana of any color.
// ---------------------------------------------------------------------------

const INTELLECT_DEVOURER: &str = "Devour Intellect — When this creature enters, each opponent exiles a card from their hand until this creature leaves the battlefield.\nBody Thief — You may play lands and cast spells from among cards exiled with this creature. If you cast a spell this way, you may spend mana as though it were mana of any color to cast it.";

/// P0 conjura o Devourer; P1 exila da mão um feitiço vermelho de {R}. Com só
/// {U} na reserva, P0 tenta conjurar `stolen` (a carta exilada pelo Devourer)
/// ou, se `false`, um feitiço vermelho que já estava no exílio por outro meio.
/// Devolve se a conjuração foi aceita e quantas cartas P0 ganhou na mão.
fn intellect_devourer(stolen: bool) -> (bool, usize) {
    use engine::types::mana::{ManaColor, ManaCostShard};
    let red = || ManaCost::Cost {
        shards: vec![ManaCostShard::Red],
        generic: 0,
    };
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let devourer = s
        .add_creature_to_hand_from_oracle(P0, "Intellect Devourer", 2, 2, INTELLECT_DEVOURER)
        .with_mana_cost(free())
        .id();
    let from_hand = s
        .add_spell_to_hand(P1, "Faísca Roubada", false)
        .with_mana_cost(red())
        .with_color(vec![ManaColor::Red])
        .from_oracle_text("Draw a card.")
        .id();
    let elsewhere = s
        .add_spell_to_exile(P1, "Faísca Alheia", false)
        .with_mana_cost(red())
        .with_color(vec![ManaColor::Red])
        .from_oracle_text("Draw a card.")
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, devourer), "conjura o Devourer");
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&from_hand].zone, Zone::Exile);
    give_mana(&mut runner, 0, &[ManaType::Blue]);
    let before = hand_size(&runner, P0);
    let cast = try_cast(&mut runner, if stolen { from_hand } else { elsewhere });
    resolve_stack(&mut runner);
    (cast, hand_size(&runner, P0) - before)
}

/// CR 609.4b + CR 406.6: a carta exilada pelo Devourer é conjurada por P0
/// pagando {R} com {U}.
#[test]
fn intellect_devourer_casts_the_stolen_card_with_any_color() {
    assert_eq!(intellect_devourer(true), (true, 1));
}

/// Controle: uma carta exilada por outro meio não entra na permissão.
#[test]
fn intellect_devourer_ignores_cards_exiled_otherwise() {
    assert_eq!(intellect_devourer(false), (false, 0));
}

// ---------------------------------------------------------------------------
// Pyxis of Pandemonium — each player exiles their top card face down; later
// each player turns those cards face up and puts the permanent cards among
// them onto the battlefield.
// ---------------------------------------------------------------------------

const PYXIS: &str = "{T}: Each player exiles the top card of their library face down.\n{7}, {T}, Sacrifice this artifact: Each player turns face up all cards they own exiled with this artifact, then puts all permanent cards among them onto the battlefield.";

/// Topo de P0: uma criatura. Topo de P1: uma criatura ou, se `false`, um
/// feitiço. Usa o {T} e depois o {7}, {T}, sacrifique. Devolve, para a carta
/// de P0 e a de P1: (zona, controlador, virada para baixo).
fn pyxis(p1_creature: bool) -> [(Zone, PlayerId, bool); 2] {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let pyxis = s
        .add_artifact_from_oracle(P0, "Pyxis of Pandemonium", PYXIS)
        .id();
    for i in 0..3 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mine = s.add_creature_to_library_top(P0, "Urso", 2, 2).id();
    let theirs = if p1_creature {
        s.add_creature_to_library_top(P1, "Lobo", 3, 3).id()
    } else {
        s.add_spell_to_library_top(P1, "Feitiço", false).id()
    };
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: pyxis,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa o {T}");
    resolve_stack(&mut runner);
    for id in [mine, theirs] {
        let obj = &runner.state().objects[&id];
        assert_eq!(
            (obj.zone, obj.face_down),
            (Zone::Exile, true),
            "{}",
            obj.name
        );
    }
    runner.state_mut().objects.get_mut(&pyxis).unwrap().tapped = false;
    give_mana(&mut runner, 0, &[ManaType::Colorless; 7]);
    runner
        .act(GameAction::ActivateAbility {
            source_id: pyxis,
            ability_index: 1,
            payment_mode: Default::default(),
        })
        .expect("ativa o {7}");
    resolve_stack(&mut runner);
    [mine, theirs].map(|id| {
        let obj = &runner.state().objects[&id];
        (obj.zone, obj.controller, obj.face_down)
    })
}

/// CR 406.3a + CR 110.2a: cada criatura exilada vira para cima e entra sob o
/// controle do seu dono.
#[test]
fn pyxis_puts_each_players_permanent_cards_onto_the_battlefield() {
    assert_eq!(
        pyxis(true),
        [
            (Zone::Battlefield, P0, false),
            (Zone::Battlefield, P1, false)
        ]
    );
}

/// Controle: o feitiço vira para cima mas fica no exílio.
#[test]
fn pyxis_leaves_nonpermanent_cards_in_exile_face_up() {
    assert_eq!(
        pyxis(false),
        [(Zone::Battlefield, P0, false), (Zone::Exile, P1, false)]
    );
}

// ---------------------------------------------------------------------------
// Custodi Squire — Will of the council: each player votes for an artifact,
// creature, or enchantment card in your graveyard; the winners return to hand.
// ---------------------------------------------------------------------------

const CUSTODI_SQUIRE: &str = "Flying\nWill of the council — When this creature enters, starting with you, each player votes for an artifact, creature, or enchantment card in your graveyard. Return each card with the most votes or tied for most votes to your hand.";

/// P0 conjura o Custodi Squire com um instantâneo no cemitério e, se
/// `with_creature`, também uma criatura. Devolve a zona final de cada carta
/// do cemitério (criatura, se houver; instantâneo) e quantos votos foram
/// pedidos.
fn custodi_squire(with_creature: bool) -> (Option<Zone>, Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let squire = s
        .add_creature_to_hand_from_oracle(P0, "Custodi Squire", 3, 3, CUSTODI_SQUIRE)
        .with_mana_cost(free())
        .id();
    let creature = with_creature.then(|| s.add_creature_to_graveyard(P0, "Urso", 2, 2).id());
    let instant = s.add_spell_to_graveyard(P0, "Raio", true).id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, squire), "conjura o Squire");
    let mut votes = 0;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            wf => {
                if format!("{wf:?}").starts_with("Vote") {
                    votes += 1;
                }
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    (creature.map(zone), zone(instant), votes)
}

/// CR 701.38b: os dois jogadores votam na criatura do cemitério, e ela volta
/// para a mão.
#[test]
fn custodi_squire_returns_the_voted_creature_card() {
    assert_eq!(custodi_squire(true), (Some(Zone::Hand), Zone::Graveyard, 2));
}

/// Controle: um instantâneo não é candidato, então não há votação.
#[test]
fn custodi_squire_never_offers_an_instant() {
    assert_eq!(custodi_squire(false), (None, Zone::Graveyard, 0));
}

// ---------------------------------------------------------------------------
// Aluren — Any player may cast creature spells with mana value 3 or less
// without paying their mana costs and as though they had flash.
// ---------------------------------------------------------------------------

const ALUREN: &str = "Any player may cast creature spells with mana value 3 or less without paying their mana costs and as though they had flash.";

/// Aluren está com P0. Na fase principal de P0, P1 (sem mana) recebe a
/// prioridade e tenta conjurar da mão uma criatura de valor de mana `mv`.
/// Devolve se a conjuração foi aceita e a zona final da criatura.
fn aluren(mv: u32) -> (bool, Zone) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Aluren", ALUREN);
    let creature = s
        .add_creature_to_hand(P1, "Fera", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: mv - 1,
        })
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    runner.act(GameAction::PassPriority).expect("P0 passa");
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1),
        "P1 recebe a prioridade: {:?}",
        runner.state().waiting_for
    );
    let cast = try_cast(&mut runner, creature);
    resolve_stack(&mut runner);
    (cast, runner.state().objects[&creature].zone)
}

/// CR 601.2b + CR 601.3b + CR 109.5: o oponente conjura de graça, no turno
/// de P0, uma criatura de valor de mana 3.
#[test]
fn aluren_lets_any_player_cast_a_small_creature_free_at_instant_speed() {
    assert_eq!(aluren(3), (true, Zone::Battlefield));
}

/// Controle: valor de mana 4 fica de fora (e P1 não tem mana).
#[test]
fn aluren_does_not_cover_mana_value_four() {
    assert_eq!(aluren(4), (false, Zone::Hand));
}

// ---------------------------------------------------------------------------
// Ashiok, Nightmare Muse — −7: cast up to three spells from among face-up cards
// your opponents own from exile without paying their mana costs.
// ---------------------------------------------------------------------------

const ASHIOK: &str = "[+1]: Create a 2/3 blue and black Nightmare creature token with \"Whenever this token attacks or blocks, each opponent exiles the top two cards of their library.\"\n[−3]: Return target nonland permanent to its owner's hand, then that player exiles a card from their hand.\n[−7]: You may cast up to three spells from among face-up cards your opponents own from exile without paying their mana costs.";

/// P0 ativa o −7 com uma mágica cara ("Draw a card.") no exílio, de `owner`,
/// virada para baixo se `face_down`. Devolve quantas cartas P0 ganhou na mão e
/// a zona final da mágica.
fn ashiok_ultimate(owner: PlayerId, face_down: bool) -> (usize, Zone) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let ashiok = s
        .add_planeswalker_from_oracle(P0, "Ashiok, Nightmare Muse", "Ashiok", 7, ASHIOK)
        .id();
    let exiled = s
        .add_spell_to_exile(owner, "Saber Exilado", false)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 3,
        })
        .from_oracle_text("Draw a card.")
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    if face_down {
        runner
            .state_mut()
            .objects
            .get_mut(&exiled)
            .expect("carta exilada")
            .face_down = true;
    }
    let before = hand_size(&runner, P0);
    runner
        .act(GameAction::ActivateAbility {
            source_id: ashiok,
            ability_index: 2,
            payment_mode: Default::default(),
        })
        .expect("ativa o −7");
    for _ in 0..80 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{exiled:?}")))
                    .or_else(|| {
                        actions
                            .iter()
                            .find(|a| format!("{a:?}").contains("selection: Some("))
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    (
        hand_size(&runner, P0) - before,
        runner.state().objects[&exiled].zone,
    )
}

/// CR 406.3 + CR 108.3 + CR 118.9: a carta virada para cima de um oponente no
/// exílio é conjurada de graça (compra 1) e vai para o cemitério do dono.
#[test]
fn ashiok_ultimate_casts_a_face_up_opponent_card_from_exile() {
    assert_eq!(ashiok_ultimate(P1, false), (1, Zone::Graveyard));
}

/// Controle: virada para baixo, ou de P0, a carta não é elegível.
#[test]
fn ashiok_ultimate_ignores_face_down_or_own_exiled_cards() {
    assert_eq!(ashiok_ultimate(P1, true), (0, Zone::Exile));
    assert_eq!(ashiok_ultimate(P0, false), (0, Zone::Exile));
}

// ---------------------------------------------------------------------------
// Geth's Summons — Corrupted: for each opponent who has three or more poison
// counters as you cast this spell, put up to one target creature card from that
// player's graveyard onto the battlefield under your control.
// ---------------------------------------------------------------------------

const GETHS_SUMMONS: &str = "Return up to one target creature card from your graveyard to the battlefield.\nCorrupted — For each opponent who has three or more poison counters as you cast this spell, put up to one target creature card from that player's graveyard onto the battlefield under your control.";

/// P1 tem `poison` marcadores de veneno e uma criatura no cemitério; P0
/// conjura Geth's Summons escolhendo essa criatura sempre que oferecida.
/// Devolve a zona e o controlador finais da criatura de P1.
fn geths_summons(poison: u32) -> (Zone, PlayerId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let summons = s
        .add_spell_to_hand_from_oracle(P0, "Geth's Summons", false, GETHS_SUMMONS)
        .with_mana_cost(free())
        .id();
    let theirs = s.add_creature_to_graveyard(P1, "Zumbi Alheio", 3, 3).id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    runner.state_mut().players[1].poison_counters = poison;
    assert!(try_cast(&mut runner, summons), "conjura Geth's Summons");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { selection, .. }
                if selection
                    .current_legal_targets
                    .contains(&engine::types::ability::TargetRef::Object(theirs)) =>
            {
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(theirs)),
                }
            }
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{theirs:?}")))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let obj = &runner.state().objects[&theirs];
    (obj.zone, obj.controller)
}

/// CR 102.2 + CR 122.1: com três venenos, P1 entra na população e a criatura
/// do cemitério dele vem para o campo sob o controle de P0.
#[test]
fn geths_summons_corrupted_steals_from_a_poisoned_opponent() {
    assert_eq!(geths_summons(3), (Zone::Battlefield, P0));
}

/// Controle: com dois venenos, não há alvo no cemitério de P1.
#[test]
fn geths_summons_ignores_an_opponent_below_three_poison() {
    assert_eq!(geths_summons(2), (Zone::Graveyard, P1));
}

const KASMINA: &str = "Each other planeswalker you control has the loyalty abilities of Kasmina.\n[+2]: Scry 1.\n[−X]: Create a 0/0 green and blue Fractal creature token. Put X +1/+1 counters on it.\n[−8]: Search your library for an instant or sorcery card that shares a color with this planeswalker, exile that card, then shuffle. You may cast that card without paying its mana cost.";

const VANILLA_WALKER: &str = "[−1]: You gain 1 life.";

/// Índices das habilidades de `id` cuja descrição contém `needle`.
fn ability_indices(runner: &GameRunner, id: ObjectId, needle: &str) -> Vec<usize> {
    runner.state().objects[&id]
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, a)| format!("{:?}", a.description).contains(needle))
        .map(|(i, _)| i)
        .collect()
}

/// P0 controla Kasmina e outro planeswalker; P1 controla um planeswalker.
/// Devolve (Kasmina, o de P0, o de P1, runner).
fn kasmina_board() -> (ObjectId, ObjectId, ObjectId, GameRunner) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let kasmina = s
        .add_planeswalker_from_oracle(P0, "Kasmina, Enigma Sage", "Kasmina", 2, KASMINA)
        .id();
    let mine = s
        .add_planeswalker_from_oracle(P0, "Andarilho Aliado", "Teste", 3, VANILLA_WALKER)
        .id();
    let theirs = s
        .add_planeswalker_from_oracle(P1, "Andarilho Rival", "Teste", 3, VANILLA_WALKER)
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    // CR 613.1f: aplica as camadas antes de ler as habilidades concedidas.
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    (kasmina, mine, theirs, runner)
}

/// CR 613.1f + CR 606.2: o outro planeswalker de P0 ganha o [+2] de Kasmina e
/// o ativa — a lealdade dele sobe de 3 para 5.
#[test]
fn kasmina_grants_her_loyalty_abilities_to_another_planeswalker() {
    let (_, mine, _, mut runner) = kasmina_board();
    let granted = ability_indices(&runner, mine, "Scry 1");
    assert_eq!(granted.len(), 1, "o aliado ganha o [+2] de Kasmina");
    runner
        .act(GameAction::ActivateAbility {
            source_id: mine,
            ability_index: granted[0],
            payment_mode: Default::default(),
        })
        .expect("ativa o [+2] emprestado");
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&mine].loyalty, Some(5));
}

/// Controle: o planeswalker do oponente não ganha nada, e Kasmina não duplica
/// as próprias habilidades.
#[test]
fn kasmina_does_not_grant_to_opponents_or_herself() {
    let (kasmina, _, theirs, runner) = kasmina_board();
    assert!(ability_indices(&runner, theirs, "Scry 1").is_empty());
    assert_eq!(ability_indices(&runner, kasmina, "Scry 1").len(), 1);
}

const MUSE_VORTEX: &str = "Exile the top X cards of your library. You may cast an instant or sorcery spell with mana value X or less from among them without paying its mana cost. Then put the exiled instant and sorcery cards that weren't cast this way into your hand and the rest on the bottom of your library in a random order.";

/// P0 conjura Muse Vortex com X=3. Topo do grimório: uma instantânea MV 1
/// ("Draw a card.") e um feitiço MV 4 se `with_spells` (senão duas criaturas),
/// mais um terreno. Devolve as zonas finais das três cartas, na ordem, e se o
/// terreno ficou entre as três últimas cartas do grimório.
fn muse_vortex(with_spells: bool) -> ([Zone; 3], bool) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for i in 0..4 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let land = s.add_land_to_library_top(P0, "Terreno Exilado").id();
    let (first, second) = if with_spells {
        let big = s
            .add_spell_to_library_top(P0, "Feitiço Caro", false)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: 4,
            })
            .from_oracle_text("Draw a card.")
            .id();
        let cheap = s
            .add_spell_to_library_top(P0, "Instantânea Barata", true)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: 1,
            })
            .from_oracle_text("Draw a card.")
            .id();
        (cheap, big)
    } else {
        let a = s.add_creature_to_library_top(P0, "Criatura A", 2, 2).id();
        let b = s.add_creature_to_library_top(P0, "Criatura B", 2, 2).id();
        (b, a)
    };
    let vortex = s
        .add_spell_to_hand_from_oracle(P0, "Muse Vortex", false, MUSE_VORTEX)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Colorless; 3]);
    assert!(try_cast(&mut runner, vortex), "conjura Muse Vortex");
    for _ in 0..80 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 3 },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{first:?}")))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let library = &st.players[0].library;
    let near_bottom = library.iter().rev().take(3).any(|&id| id == land);
    (
        [
            st.objects[&first].zone,
            st.objects[&second].zone,
            st.objects[&land].zone,
        ],
        near_bottom,
    )
}

/// CR 608.2c + CR 400.7: a instantânea é conjurada de graça (vai ao cemitério),
/// o feitiço caro que não foi conjurado vai para a mão e o terreno vai para o
/// fundo do grimório.
#[test]
fn muse_vortex_casts_one_and_hands_back_the_other_instants_and_sorceries() {
    assert_eq!(
        muse_vortex(true),
        ([Zone::Graveyard, Zone::Hand, Zone::Library], true)
    );
}

/// Controle: sem instantâneas nem feitiços, nada vai para a mão — tudo volta
/// para o fundo do grimório.
#[test]
fn muse_vortex_sends_non_instant_sorcery_cards_to_the_bottom() {
    assert_eq!(
        muse_vortex(false),
        ([Zone::Library, Zone::Library, Zone::Library], true)
    );
}

const WURMQUAKE: &str = "Corrupted — Create an X/X green Phyrexian Wurm creature token with trample and toxic 1, where X is the amount of mana spent to cast this spell. Then for each opponent with three or more poison counters, you create another one of those tokens.";

/// P0 conjura Wurmquake pagando {2}; P1 tem `poison` marcadores de veneno.
/// Devolve as fichas Wurm de P0 como (poder, resistência).
fn wurmquake(poison: u32) -> Vec<(i32, i32)> {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Wurmquake", false, WURMQUAKE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 2,
        })
        .id();
    let mut runner = s.build();
    runner.state_mut().players[1].poison_counters = poison;
    give_mana(&mut runner, 0, &[ManaType::Colorless; 2]);
    assert!(try_cast(&mut runner, spell), "conjura Wurmquake");
    resolve_stack(&mut runner);
    let st = runner.state();
    st.battlefield
        .iter()
        .filter_map(|id| st.objects.get(id))
        .filter(|o| o.controller == P0 && o.name.contains("Wurm"))
        .map(|o| (o.power.unwrap_or(0), o.toughness.unwrap_or(0)))
        .collect()
}

/// CR 122.1 + CR 111.1: com um oponente envenenado (3+), P0 cria outra ficha
/// igual — duas Wurms 2/2.
#[test]
fn wurmquake_creates_another_token_per_poisoned_opponent() {
    assert_eq!(wurmquake(3), vec![(2, 2), (2, 2)]);
}

/// Controle: com 2 venenos, só a primeira ficha.
#[test]
fn wurmquake_creates_one_token_without_a_poisoned_opponent() {
    assert_eq!(wurmquake(2), vec![(2, 2)]);
}

/// Capítulo II de Vault 12: The Necropolis, como mágica.
const VAULT_12_CHAPTER_II: &str = "Create X 2/2 black Zombie Mutant creature tokens, where X is the total number of rad counters among players.";

/// P0 tem `mine` marcadores de radiação e P1 tem `theirs`; devolve quantas
/// fichas Zombie Mutant P0 cria.
fn vault_12_chapter_ii(mine: u32, theirs: u32) -> usize {
    use engine::types::player::PlayerCounterKind;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Vault 12: The Necropolis", false, VAULT_12_CHAPTER_II)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner.state_mut().players[0].add_player_counters(&PlayerCounterKind::Rad, mine);
    runner.state_mut().players[1].add_player_counters(&PlayerCounterKind::Rad, theirs);
    assert!(try_cast(&mut runner, spell), "conjura");
    resolve_stack(&mut runner);
    let st = runner.state();
    st.battlefield
        .iter()
        .filter_map(|id| st.objects.get(id))
        .filter(|o| o.controller == P0 && o.name.contains("Zombie"))
        .count()
}

/// CR 122.1: X soma os marcadores de radiação de todos os jogadores (1 + 2).
#[test]
fn vault_12_counts_rad_counters_among_all_players() {
    assert_eq!(vault_12_chapter_ii(1, 2), 3);
}

/// Controle: sem radiação, nenhuma ficha.
#[test]
fn vault_12_creates_nothing_without_rad_counters() {
    assert_eq!(vault_12_chapter_ii(0, 0), 0);
}

const NOT_FORGOTTEN: &str = "Put target card from a graveyard on your choice of the top or bottom of its owner's library. Create a 1/1 white Spirit creature token with flying.";

/// P0 conjura Not Forgotten mirando uma carta no cemitério de P1 e escolhe o
/// topo (`top`) ou o fundo. Devolve (zona da carta, posição no grimório de P1
/// — 0 = topo —, tamanho do grimório de P1, fichas Spirit de P0).
fn not_forgotten(top: bool) -> (Zone, Option<usize>, usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for i in 0..3 {
        s.add_card_to_library_top(P1, &format!("Grimório P1 {i}"));
    }
    let buried = s.add_creature_to_graveyard(P1, "Lembrado", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Not Forgotten", false, NOT_FORGOTTEN)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&spell].card_id;
    let cast = runner.act(GameAction::CastSpell {
        object_id: spell,
        card_id,
        targets: vec![buried],
        payment_mode: Default::default(),
    });
    if cast.is_err() {
        assert!(try_cast(&mut runner, spell), "conjura Not Forgotten");
    }
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TopOrBottomChoice { .. } => {
                let actions = engine::ai_support::legal_actions(st);
                let want = if top { "top: true" } else { "top: false" };
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(want))
                    .cloned()
                    .expect("escolha topo/fundo")
            }
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{buried:?}")))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let library = &st.players[1].library;
    let spirits = st
        .battlefield
        .iter()
        .filter_map(|id| st.objects.get(id))
        .filter(|o| o.controller == P0 && o.name.contains("Spirit"))
        .count();
    (
        st.objects[&buried].zone,
        library.iter().position(|&id| id == buried),
        library.len(),
        spirits,
    )
}

/// CR 401.1 + CR 608.2d: a carta vai para o topo do grimório do dono e P0
/// ganha o Spirit.
#[test]
fn not_forgotten_puts_the_card_on_top_when_chosen() {
    assert_eq!(not_forgotten(true), (Zone::Library, Some(0), 4, 1));
}

/// Controle: escolhendo o fundo, a carta fica embaixo de todas.
#[test]
fn not_forgotten_puts_the_card_on_the_bottom_when_chosen() {
    assert_eq!(not_forgotten(false), (Zone::Library, Some(3), 4, 1));
}

// ---------------------------------------------------------------------------
// Runner's Bane — Enchant creature with power 3 or less.
// ---------------------------------------------------------------------------

const RUNNERS_BANE: &str = "Enchant creature with power 3 or less\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.";

/// P0 conjura Runner's Bane (de graça) mirando uma criatura de P1 com poder
/// `power`. Se `pump`, depois conjura "+2/+0" na criatura encantada. Devolve se
/// o alvo foi aceito, se a criatura ficou virada e a zona final da aura.
fn runners_bane(power: i32, pump: bool) -> (bool, bool, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let creature = s.add_creature(P1, "Corredor", power, 4).id();
    let aura = s
        .add_spell_to_hand(P0, "Runner's Bane", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .with_mana_cost(free())
        .from_oracle_text_with_keywords(&["Enchant"], RUNNERS_BANE)
        .id();
    let growth = s
        .add_spell_to_hand(P0, "Impulso", true)
        .with_mana_cost(free())
        .from_oracle_text("Target creature gets +2/+0 until end of turn.")
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    let accepted = runner
        .cast(aura)
        .target_object(creature)
        .try_resolve()
        .is_ok();
    if accepted && pump {
        runner.cast(growth).target_object(creature).resolve();
    }
    let st = runner.state();
    (
        accepted,
        st.objects[&creature].tapped,
        st.objects[&aura].zone,
    )
}

/// CR 303.4a + CR 702.5a: poder 3 é alvo legal; a aura entra e vira a criatura.
#[test]
fn runners_bane_enchants_a_creature_with_power_three() {
    assert_eq!(runners_bane(3, false), (true, true, Zone::Battlefield));
}

/// Controle: poder 4 não é alvo legal e a aura fica na mão.
#[test]
fn runners_bane_cannot_target_a_creature_with_power_four() {
    assert_eq!(runners_bane(4, false), (false, false, Zone::Hand));
}

/// CR 704.5m: com o poder levado a 5, a criatura deixa de ser legal e a aura
/// vai para o cemitério.
#[test]
fn runners_bane_falls_off_when_the_power_grows() {
    assert_eq!(runners_bane(3, true), (true, true, Zone::Graveyard));
}

// ---------------------------------------------------------------------------
// Spectra Ward — protection from each color; doesn't remove Auras.
// ---------------------------------------------------------------------------

const SPECTRA_WARD: &str = "Enchant creature\nEnchanted creature gets +2/+2 and has protection from each color. This effect doesn't remove Auras. (It can't be blocked, targeted, or dealt damage by anything that's white, blue, black, red, or green.)";

/// P0 tem uma criatura 2/2; se `enchant`, conjura Spectra Ward (branca) nela.
/// Depois tenta conjurar um raio vermelho na criatura. Devolve a zona da
/// aura, a força da criatura e se o raio aceitou o alvo.
fn spectra_ward(enchant: bool) -> (Zone, i32, bool) {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let creature = s.add_creature(P0, "Guardião", 2, 2).id();
    let aura = s
        .add_spell_to_hand(P0, "Spectra Ward", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .with_mana_cost(free())
        .from_oracle_text_with_keywords(&["Enchant"], SPECTRA_WARD)
        .with_color(vec![ManaColor::White])
        .id();
    let bolt = s
        .add_spell_to_hand(P0, "Raio", true)
        .with_mana_cost(free())
        .from_oracle_text("Raio deals 1 damage to target creature.")
        .with_color(vec![ManaColor::Red])
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    if enchant {
        runner.cast(aura).target_object(creature).resolve();
    }
    let bolt_ok = runner
        .cast(bolt)
        .target_object(creature)
        .try_resolve()
        .is_ok();
    let st = runner.state();
    (
        st.objects[&aura].zone,
        st.objects[&creature].power.unwrap_or(0),
        bolt_ok,
    )
}

/// CR 702.16b + CR 702.16n: a aura branca continua presa (não remove auras),
/// a criatura vira 4/4 e o raio vermelho não pode mirá-la.
#[test]
fn spectra_ward_protects_from_red_and_stays_attached() {
    assert_eq!(spectra_ward(true), (Zone::Battlefield, 4, false));
}

/// Controle: sem a aura, o raio vermelho mira a criatura normalmente.
#[test]
fn spectra_ward_control_bolt_targets_unprotected_creature() {
    assert_eq!(spectra_ward(false), (Zone::Hand, 2, true));
}

// ---------------------------------------------------------------------------
// Karmic Justice — Whenever a spell or ability an opponent controls destroys a
// noncreature permanent you control, you may destroy target permanent that
// opponent controls.
// ---------------------------------------------------------------------------

const KARMIC_JUSTICE: &str = "Whenever a spell or ability an opponent controls destroys a noncreature permanent you control, you may destroy target permanent that opponent controls.";

/// P0 tem Karmic Justice, um artefato e uma criatura; P1 tem uma criatura.
/// `caster` conjura "Destroy target <victim>." mirando a permanente de P0
/// (`artifact` escolhe o artefato ou a criatura). Devolve a zona da criatura
/// de P1 e a zona da vítima.
fn karmic_justice(caster: PlayerId, artifact: bool) -> (Zone, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Karmic Justice", KARMIC_JUSTICE);
    let relic = s
        .add_artifact_from_oracle(P0, "Relíquia", "Sacrifice this artifact: You gain 1 life.")
        .id();
    let guard = s.add_creature(P0, "Sentinela", 2, 2).id();
    let theirs = s.add_creature(P1, "Invasor", 3, 3).id();
    let victim = if artifact { relic } else { guard };
    let spell = s
        .add_spell_to_hand(caster, "Ruína", true)
        .with_mana_cost(free())
        .from_oracle_text("Destroy target permanent.")
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    if caster == P1 {
        runner.act(GameAction::PassPriority).expect("P0 passa");
    }
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("conjura Ruína");
    let mut spell_target_chosen = false;
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                // Primeiro alvo: a vítima da Ruína; depois, a criatura de P1.
                let want = if spell_target_chosen { theirs } else { victim };
                let found = actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{want:?}")))
                    .cloned();
                if found.is_some() {
                    spell_target_chosen = true;
                }
                found
                    .or_else(|| {
                        actions
                            .iter()
                            .find(|a| format!("{a:?}").contains("true"))
                            .cloned()
                    })
                    .or_else(|| actions.first().cloned())
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (st.objects[&theirs].zone, st.objects[&victim].zone)
}

/// CR 701.8a + CR 603.2: P1 destrói o artefato de P0 e Karmic Justice destrói
/// a criatura de P1.
#[test]
fn karmic_justice_retaliates_when_an_opponent_destroys_a_noncreature_permanent() {
    assert_eq!(karmic_justice(P1, true), (Zone::Graveyard, Zone::Graveyard));
}

/// Controle: P0 destruindo o próprio artefato não dispara.
#[test]
fn karmic_justice_ignores_your_own_destroy_spell() {
    assert_eq!(
        karmic_justice(P0, true),
        (Zone::Battlefield, Zone::Graveyard)
    );
}

/// Controle: criatura destruída não é "noncreature permanent".
#[test]
fn karmic_justice_ignores_a_destroyed_creature() {
    assert_eq!(
        karmic_justice(P1, false),
        (Zone::Battlefield, Zone::Graveyard)
    );
}

// ---------------------------------------------------------------------------
// Devious Cover-Up — counter, exile instead, shuffle up to four target cards
// from your graveyard into your library.
// ---------------------------------------------------------------------------

const DEVIOUS_COVER_UP: &str = "Counter target spell. If that spell is countered this way, exile it instead of putting it into its owner's graveyard. You may shuffle up to four target cards from your graveyard into your library.";

/// P1 conjura "Draw a card." no turno de P0; P0 responde com Devious Cover-Up
/// mirando a mágica e `picked` cartas do próprio cemitério (de três). Devolve a
/// zona da mágica de P1, as zonas das três cartas do cemitério e o tamanho do
/// grimório de P0.
fn devious_cover_up(picked: usize) -> (Zone, Vec<Zone>, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let cover = s
        .add_spell_to_hand(P0, "Devious Cover-Up", true)
        .with_mana_cost(free())
        .from_oracle_text(DEVIOUS_COVER_UP)
        .id();
    let theirs = s
        .add_spell_to_hand(P1, "Pesquisa", true)
        .with_mana_cost(free())
        .from_oracle_text("Draw a card.")
        .id();
    let graves: Vec<ObjectId> = (0..3)
        .map(|i| {
            s.add_spell_to_graveyard(P0, &format!("Lembrança {i}"), false)
                .id()
        })
        .collect();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    runner.act(GameAction::PassPriority).expect("P0 passa");
    let mut commit = runner.cast(theirs).commit();
    commit.act(GameAction::PassPriority).expect("P1 passa");
    let mut targets = vec![theirs];
    targets.extend(graves.iter().take(picked).copied());
    commit
        .cast(cover)
        .target_objects(&targets)
        .accept_optional()
        .resolve();
    resolve_stack(&mut runner);
    let st = runner.state();
    (
        st.objects[&theirs].zone,
        graves.iter().map(|g| st.objects[g].zone).collect(),
        st.players[0].library.len(),
    )
}

/// CR 701.6a + CR 608.2c: a mágica de P1 vai para o exílio e as duas cartas
/// escolhidas voltam ao grimório de P0.
#[test]
fn devious_cover_up_exiles_the_spell_and_shuffles_two_cards_back() {
    assert_eq!(
        devious_cover_up(2),
        (
            Zone::Exile,
            vec![Zone::Library, Zone::Library, Zone::Graveyard],
            7
        )
    );
}

/// Controle: sem cartas escolhidas, o cemitério fica intacto.
#[test]
fn devious_cover_up_without_graveyard_targets_only_counters() {
    assert_eq!(
        devious_cover_up(0),
        (
            Zone::Exile,
            vec![Zone::Graveyard, Zone::Graveyard, Zone::Graveyard],
            5
        )
    );
}

// ---------------------------------------------------------------------------
// Psychic Possession / Curse of Fool's Wisdom — Auras that enchant a player and
// trigger when that player draws.
// ---------------------------------------------------------------------------

const PSYCHIC_POSSESSION: &str = "Enchant opponent\nSkip your draw step.\nWhenever enchanted opponent draws a card, you may draw a card.";
const CURSE_OF_FOOLS_WISDOM: &str = "Enchant player\nWhenever enchanted player draws a card, they lose 2 life and you gain 2 life.\nMadness {3}{B} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)";

/// P0 conjura a aura `text` em `enchanted`; depois `drawer` conjura "Draw a
/// card." (no turno de P0). Devolve (variação da mão de P0, vida de P0, vida
/// de P1) após aceitar qualquer "você pode". Quando P0 conjura o Estudo, ele
/// sai da mão e a compra repõe: variação 0.
fn player_aura_draw(
    name: &str,
    text: &str,
    enchanted: PlayerId,
    drawer: PlayerId,
) -> (isize, i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_spell_to_hand(P0, name, false)
        .as_enchantment()
        .with_subtypes(vec!["Aura", "Curse"])
        .with_mana_cost(free())
        .from_oracle_text_with_keywords(&["Enchant", "Madness"], text)
        .id();
    let draw = s
        .add_spell_to_hand(drawer, "Estudo", true)
        .with_mana_cost(free())
        .from_oracle_text("Draw a card.")
        .id();
    for i in 0..6 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    runner.cast(aura).target_player(enchanted).resolve();
    assert_eq!(
        runner.state().objects[&aura].zone,
        Zone::Battlefield,
        "a aura entra"
    );
    let before = hand_size(&runner, P0);
    if drawer == P1 {
        runner.act(GameAction::PassPriority).expect("P0 passa");
    }
    let card_id = runner.state().objects[&draw].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: draw,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("conjura Estudo");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains("true"))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    (
        hand_size(&runner, P0) as isize - before as isize,
        life(&runner, P0),
        life(&runner, P1),
    )
}

/// CR 303.4 + CR 603.2: P1 (encantado) compra e P0 pode comprar também.
#[test]
fn psychic_possession_draws_when_the_enchanted_opponent_draws() {
    assert_eq!(
        player_aura_draw("Psychic Possession", PSYCHIC_POSSESSION, P1, P1),
        (1, 20, 20)
    );
}

/// Controle: P0 comprando não dispara a aura (só a própria compra conta).
#[test]
fn psychic_possession_ignores_your_own_draws() {
    assert_eq!(
        player_aura_draw("Psychic Possession", PSYCHIC_POSSESSION, P1, P0),
        (0, 20, 20)
    );
}

/// CR 303.4 + CR 603.2: o jogador amaldiçoado compra, perde 2 e P0 ganha 2.
#[test]
fn curse_of_fools_wisdom_drains_when_the_cursed_player_draws() {
    assert_eq!(
        player_aura_draw("Curse of Fool's Wisdom", CURSE_OF_FOOLS_WISDOM, P1, P1),
        (0, 22, 18)
    );
}

/// Controle: P0 comprando não dispara a maldição posta em P1.
#[test]
fn curse_of_fools_wisdom_ignores_other_players_draws() {
    assert_eq!(
        player_aura_draw("Curse of Fool's Wisdom", CURSE_OF_FOOLS_WISDOM, P1, P0),
        (0, 20, 20)
    );
}

// ---------------------------------------------------------------------------
// Soul Diviner — {T}, Remove a counter from an artifact, creature, land, or
// planeswalker you control: Draw a card.
// ---------------------------------------------------------------------------

const SOUL_DIVINER: &str = "{T}, Remove a counter from an artifact, creature, land, or planeswalker you control: Draw a card.";

/// P0 controla Soul Diviner e um artefato com `counters` marcadores +1/+1.
/// Devolve se a ativação foi aceita, a variação da mão de P0 e os marcadores
/// que sobraram no artefato.
fn soul_diviner(counters: u32) -> (bool, usize, u32) {
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let diviner = s
        .add_creature_from_oracle(P0, "Soul Diviner", 2, 3, SOUL_DIVINER)
        .id();
    let relic = {
        let mut b = s.add_artifact_from_oracle(P0, "Relicário", "{1}: You gain 1 life.");
        if counters > 0 {
            b.with_plus_counters(counters);
        }
        b.id()
    };
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    let before = hand_size(&runner, P0);
    let ok = runner
        .act(GameAction::ActivateAbility {
            source_id: diviner,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok();
    if ok {
        for _ in 0..40 {
            let st = runner.state();
            if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
                break;
            }
            let action = match &st.waiting_for {
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                _ => {
                    let actions = engine::ai_support::legal_actions(st);
                    actions
                        .iter()
                        .find(|a| format!("{a:?}").contains(&format!("{relic:?}")))
                        .or_else(|| actions.first())
                        .cloned()
                        .expect("ação")
                }
            };
            runner.act(action).expect("ação aceita");
        }
    }
    let st = runner.state();
    let left = st.objects[&relic]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (ok, hand_size(&runner, P0) - before, left)
}

/// CR 602.2b + CR 601.2h: tira o marcador do artefato e compra uma carta.
#[test]
fn soul_diviner_removes_a_counter_from_an_artifact_to_draw() {
    assert_eq!(soul_diviner(2), (true, 1, 1));
}

/// Controle: sem marcadores em permanentes, o custo não pode ser pago.
#[test]
fn soul_diviner_cannot_activate_without_counters() {
    let (ok, drew, _) = soul_diviner(0);
    assert!(!ok || drew == 0, "sem marcador não há compra");
}

// ---------------------------------------------------------------------------
// Groom's Finery / Bride's Gown — bonus while the partner Equipment is attached
// to a creature you control.
// ---------------------------------------------------------------------------

const GROOMS_FINERY: &str = "Equipped creature gets +2/+0. It gets an additional +0/+2 and has deathtouch as long as an Equipment named Bride's Gown is attached to a creature you control.\nEquip {2} ({2}: Attach to target creature you control. Equip only as a sorcery.)";
const BRIDES_GOWN: &str = "Equipped creature gets +2/+0. It gets an additional +0/+2 and has first strike as long as an Equipment named Groom's Finery is attached to a creature you control.\nEquip {2} ({2}: Attach to target creature you control. Equip only as a sorcery.)";

/// Ativa o Equip {2} de `equipment` em `host`, pagando com mana incolor.
fn equip(runner: &mut GameRunner, equipment: ObjectId, host: ObjectId) {
    give_mana(runner, 0, &[ManaType::Colorless, ManaType::Colorless]);
    runner
        .act(GameAction::ActivateAbility {
            source_id: equipment,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa Equip");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{host:?}")))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
}

/// P0 equipa Groom's Finery no Noivo; se `gown`, equipa Bride's Gown na Noiva.
/// Devolve (força, resistência, toque mortífero) do Noivo e (força, resistência,
/// iniciativa) da Noiva.
fn wedding(gown: bool) -> ((i32, i32, bool), (i32, i32, bool)) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let groom = s.add_creature(P0, "Noivo", 2, 2).id();
    let bride = s.add_creature(P0, "Noiva", 2, 2).id();
    let finery = s
        .add_artifact_from_oracle(P0, "Groom's Finery", GROOMS_FINERY)
        .with_subtypes(vec!["Equipment"])
        .id();
    let gown_id = s
        .add_artifact_from_oracle(P0, "Bride's Gown", BRIDES_GOWN)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = s.build();
    equip(&mut runner, finery, groom);
    if gown {
        equip(&mut runner, gown_id, bride);
    }
    let st = runner.state();
    let stats = |id: ObjectId, kw: Keyword| {
        let o = &st.objects[&id];
        (
            o.power.unwrap_or(0),
            o.toughness.unwrap_or(0),
            o.has_keyword(&kw),
        )
    };
    (
        stats(groom, Keyword::Deathtouch),
        stats(bride, Keyword::FirstStrike),
    )
}

/// CR 301.5a + CR 701.3a: com as duas peças equipadas, o Noivo fica 4/4 com
/// toque mortífero e a Noiva 4/4 com iniciativa.
#[test]
fn grooms_finery_and_brides_gown_complete_each_other() {
    assert_eq!(wedding(true), ((4, 4, true), (4, 4, true)));
}

/// Controle: só com Groom's Finery, o Noivo ganha apenas +2/+0.
#[test]
fn grooms_finery_alone_gives_only_the_base_bonus() {
    assert_eq!(wedding(false), ((4, 2, false), (2, 2, false)));
}

// ---------------------------------------------------------------------------
// Timeline Inquiry — Draw three cards. Then discard a card unless this spell was
// cast using teamwork.
// ---------------------------------------------------------------------------

const TIMELINE_INQUIRY: &str = "Teamwork 2 (As an additional cost to cast this spell, you may tap any number of creatures you control with total power 2 or more.)\nDraw three cards. Then discard a card unless this spell was cast using teamwork.";

/// P0 conjura Timeline Inquiry pagando (ou não) Teamwork com uma criatura de
/// força 2. Devolve (variação da mão de P0, cartas no cemitério de P0 além da
/// própria mágica).
fn timeline_inquiry(teamwork: bool) -> (isize, usize) {
    use engine::types::game_state::PayCostKind;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let tapper = s.add_creature(P0, "Parceira", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Timeline Inquiry", false, TIMELINE_INQUIRY)
        .with_mana_cost(free())
        .id();
    for i in 0..6 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    let before = hand_size(&runner, P0) as isize;
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("conjura Timeline Inquiry");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match st.waiting_for.clone() {
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost {
                index: if teamwork { 0 } else { 1 },
            },
            WaitingFor::PayCost {
                kind: PayCostKind::TapCreatures { .. },
                ..
            } => GameAction::SelectCards {
                cards: vec![tapper],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let discarded = st.players[0]
        .graveyard
        .iter()
        .filter(|&&id| id != spell)
        .count();
    (hand_size(&runner, P0) as isize - before, discarded)
}

/// CR 702.194a + CR 608.2c: com Teamwork pago, compra três e não descarta.
#[test]
fn timeline_inquiry_with_teamwork_keeps_all_three_cards() {
    assert_eq!(timeline_inquiry(true), (2, 0));
}

/// Controle: sem Teamwork, compra três e descarta uma.
#[test]
fn timeline_inquiry_without_teamwork_discards_one() {
    assert_eq!(timeline_inquiry(false), (1, 1));
}

// ---------------------------------------------------------------------------
// Phyrexian Ingester — Imprint: exile target nontoken creature; this creature
// gets +X/+Y, where X is the exiled creature card's power and Y is its
// toughness.
// ---------------------------------------------------------------------------

const PHYREXIAN_INGESTER: &str = "Imprint — When this creature enters, you may exile target nontoken creature.\nThis creature gets +X/+Y, where X is the exiled creature card's power and Y is its toughness.";

/// P1 tem uma criatura 4/5; P0 conjura Phyrexian Ingester (3/3) mirando-a e,
/// se `imprint`, aceita exilá-la. Devolve a zona da criatura de P1 e a força e
/// a resistência do Ingester.
fn phyrexian_ingester(imprint: bool) -> (Zone, i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let ingester = s
        .add_creature_to_hand_from_oracle(P0, "Phyrexian Ingester", 3, 3, PHYREXIAN_INGESTER)
        .with_mana_cost(free())
        .id();
    let theirs = s.add_creature(P1, "Gigante", 4, 5).id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, ingester), "conjura o Ingester");
    let needle = format!("{theirs:?}");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| {
                        matches!(a, GameAction::DecideOptionalEffect { accept } if *accept == imprint)
                    })
                    .or_else(|| actions.iter().find(|a| format!("{a:?}").contains(&needle)))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let me = &st.objects[&ingester];
    (
        st.objects[&theirs].zone,
        me.power.unwrap_or(0),
        me.toughness.unwrap_or(0),
    )
}

/// CR 607.2a + CR 613.4c: a criatura 4/5 exilada dá +4/+5 — o Ingester vira 7/8.
#[test]
fn phyrexian_ingester_gets_the_exiled_creatures_power_and_toughness() {
    assert_eq!(phyrexian_ingester(true), (Zone::Exile, 7, 8));
}

/// Controle: sem exilar nada, o Ingester fica 3/3.
#[test]
fn phyrexian_ingester_without_an_imprint_stays_three_three() {
    assert_eq!(phyrexian_ingester(false), (Zone::Battlefield, 3, 3));
}

// ---------------------------------------------------------------------------
// Soldevi Sage — "{T}, Sacrifice two lands: Draw three cards, then discard one
// of them." (também Krovikan Sorcerer e Casting of Bones: "draw N cards, then
// discard one of them")
// ---------------------------------------------------------------------------

const SOLDEVI_SAGE: &str = "{T}, Sacrifice two lands: Draw three cards, then discard one of them.";

/// P0 tem uma carta antiga na mão e três no topo do grimório. Ativa a carta e
/// responde ao descarte com a primeira opção. Devolve (opções do descarte,
/// cartas compradas, carta antiga, zona da carta antiga, mão final).
fn draw_then_discard(text: &str) -> (Vec<ObjectId>, Vec<ObjectId>, ObjectId, Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let sage = s
        .add_creature_from_oracle(P0, "Soldevi Sage", 1, 1, text)
        .id();
    for i in 0..2 {
        s.add_land(P0, &format!("Terreno {i}"));
    }
    let old = s.add_card_to_hand(P0, "Velha");
    let drawn: Vec<ObjectId> = (0..3)
        .map(|i| s.add_card_to_library_top(P0, &format!("Topo {i}")))
        .collect();
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: sage,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa");
    let mut offered = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::DiscardChoice { cards, .. } => {
                offered = cards.clone();
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![cards[0]],
                    })
                    .expect("descarta");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    let old_zone = runner.state().objects[&old].zone;
    (offered, drawn, old, old_zone, hand_size(&runner, P0))
}

#[test]
fn soldevi_sage_discards_one_of_the_three_drawn_cards() {
    let (mut offered, mut drawn, old, old_zone, hand) = draw_then_discard(SOLDEVI_SAGE);
    offered.sort_by_key(|id| id.0);
    drawn.sort_by_key(|id| id.0);
    assert_eq!(
        offered, drawn,
        "só as cartas compradas podem ser descartadas"
    );
    assert!(!offered.contains(&old));
    assert_eq!(old_zone, Zone::Hand);
    assert_eq!(hand, 3, "a antiga mais duas das compradas");
}

/// Controle: "discard a card" deixa qualquer carta da mão como opção.
#[test]
fn draw_then_discard_a_card_offers_the_whole_hand() {
    let (offered, _drawn, old, _zone, hand) =
        draw_then_discard("{T}, Sacrifice two lands: Draw three cards, then discard a card.");
    assert!(offered.contains(&old), "a carta antiga também é opção");
    assert_eq!(offered.len(), 4);
    assert_eq!(hand, 3);
}

// ---------------------------------------------------------------------------
// Apocalypse Hydra — "This creature enters with X +1/+1 counters on it. If X is
// 5 or more, it enters with an additional X +1/+1 counters on it."
// ---------------------------------------------------------------------------

const APOCALYPSE_HYDRA: &str = "This creature enters with X +1/+1 counters on it. If X is 5 or more, it enters with an additional X +1/+1 counters on it.\n{1}{R}, Remove a +1/+1 counter from this creature: It deals 1 damage to any target.";

/// Marcadores +1/+1 da Hydra depois de conjurá-la com X.
fn apocalypse_hydra(x: u32) -> u32 {
    use engine::types::mana::ManaCostShard;
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let hydra = s
        .add_creature_to_hand_from_oracle(P0, "Apocalypse Hydra", 0, 0, APOCALYPSE_HYDRA)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &vec![ManaType::Colorless; x as usize]);
    assert!(try_cast(&mut runner, hydra), "conjura a Hydra");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let obj = &runner.state().objects[&hydra];
    assert_eq!(obj.zone, Zone::Battlefield);
    obj.counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn apocalypse_hydra_doubles_its_counters_when_x_is_five_or_more() {
    assert_eq!(apocalypse_hydra(5), 10);
    assert_eq!(apocalypse_hydra(6), 12);
}

/// Controle: com X abaixo de 5 só entra com os X marcadores.
#[test]
fn apocalypse_hydra_below_five_enters_with_just_x_counters() {
    assert_eq!(apocalypse_hydra(4), 4);
}

// ---------------------------------------------------------------------------
// Feast of the Victorious Dead — "At the beginning of your end step, if one or
// more creatures died this turn, you gain that much life and distribute that
// many +1/+1 counters among any number of creatures you control."
// ---------------------------------------------------------------------------

const FEAST_OF_THE_VICTORIOUS_DEAD: &str = "At the beginning of your end step, if one or more creatures died this turn, you gain that much life and distribute that many +1/+1 counters among any number of creatures you control.";

/// Mata `deaths` criaturas do oponente, vai à etapa final e resolve o gatilho.
/// Devolve (vida ganha, total de marcadores +1/+1 nas criaturas de P0).
fn feast_after_deaths(deaths: usize) -> (i32, u32) {
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(
        P0,
        "Feast of the Victorious Dead",
        FEAST_OF_THE_VICTORIOUS_DEAD,
    );
    let a = s.add_creature(P0, "Bear A", 2, 2).id();
    let b = s.add_creature(P0, "Bear B", 2, 2).id();
    let victims: Vec<_> = (0..deaths)
        .map(|i| s.add_creature(P1, &format!("Victim {i}"), 1, 1).id())
        .collect();
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        let mut events = Vec::new();
        for v in &victims {
            engine::game::zones::move_to_zone(st, *v, Zone::Graveyard, &mut events);
        }
    }
    let life_before = runner.state().players[0].life;
    runner.advance_to_end_step();
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
            && st.phase == Phase::End
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        if runner.act(action).is_err() {
            break;
        }
    }
    let st = runner.state();
    let counters: u32 = [a, b]
        .iter()
        .map(|id| {
            st.objects[id]
                .counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0)
        })
        .sum();
    (st.players[0].life - life_before, counters)
}

#[test]
fn feast_of_the_victorious_dead_gains_and_distributes_per_creature_died() {
    assert_eq!(feast_after_deaths(2), (2, 2));
    assert_eq!(feast_after_deaths(3), (3, 3));
}

/// Controle: sem nenhuma criatura morta no turno, o gatilho não faz nada.
#[test]
fn feast_of_the_victorious_dead_without_deaths_does_nothing() {
    assert_eq!(feast_after_deaths(0), (0, 0));
}

// ---------------------------------------------------------------------------
// Escape Velocity — "Enchant creature / Enchanted creature gets +1/+0 and has
// haste. / Escape—{1}{R}, Exile two other cards from your graveyard."
// ---------------------------------------------------------------------------

const ESCAPE_VELOCITY: &str = "Enchant creature\nEnchanted creature gets +1/+0 and has haste.\nEscape—{1}{R}, Exile two other cards from your graveyard. (You may cast this card from your graveyard for its escape cost.)";

/// Escape Velocity no cemitério de P0 com `others` outros cards; P0 tem {1}{R}
/// e um 2/2. Devolve (conjurou do cemitério, zona da aura, cards restantes no
/// cemitério, força do 2/2).
fn escape_velocity(others: usize) -> (bool, Zone, usize, i32) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_spell_to_hand(P0, "Escape Velocity", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .from_oracle_text_with_keywords(&["Enchant", "Escape"], ESCAPE_VELOCITY)
        .id();
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    for i in 0..others {
        s.add_spell_to_graveyard(P0, &format!("Lixo {i}"), true);
    }
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        let mut events = Vec::new();
        engine::game::zones::move_to_zone(st, aura, Zone::Graveyard, &mut events);
    }
    give_mana(&mut runner, 0, &[ManaType::Red, ManaType::Colorless]);
    let cast = try_cast(&mut runner, aura);
    if cast {
        drive_preferring(&mut runner, bear);
    }
    let st = runner.state();
    (
        cast,
        st.objects[&aura].zone,
        st.players[0].graveyard.len(),
        st.objects[&bear].power.unwrap_or(0),
    )
}

/// CR 702.138a: com dois outros cards no cemitério, paga {1}{R} e exila os dois;
/// a aura entra encantando o 2/2, que vira 3/2.
#[test]
fn escape_velocity_escapes_from_the_graveyard() {
    assert_eq!(escape_velocity(2), (true, Zone::Battlefield, 0, 3));
}

/// Controle: com só um outro card no cemitério, o custo de escape não pode ser pago.
#[test]
fn escape_velocity_cannot_escape_without_two_other_cards() {
    let (cast, zone, _, power) = escape_velocity(1);
    assert!(!cast || zone != Zone::Battlefield);
    assert_eq!(power, 2);
}

// ---------------------------------------------------------------------------
// Elite Arcanist — "When this creature enters, you may exile an instant card
// from your hand. / {X}, {T}: Copy the exiled card. You may cast the copy
// without paying its mana cost. X is the mana value of the exiled card."
// ---------------------------------------------------------------------------

const ELITE_ARCANIST: &str = "When this creature enters, you may exile an instant card from your hand.\n{X}, {T}: Copy the exiled card. You may cast the copy without paying its mana cost. X is the mana value of the exiled card.";

/// P0 conjura Elite Arcanist, exila "Visão" (instantânea {1}{U}: compre dois
/// cards) e ativa a habilidade com `mana` manas incolores. Devolve (ativação
/// aceita, cards comprados pela cópia).
fn elite_arcanist(mana: usize) -> (bool, usize) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let arcanist = s
        .add_creature_to_hand_from_oracle(P0, "Elite Arcanist", 1, 1, ELITE_ARCANIST)
        .with_mana_cost(free())
        .id();
    let vision = s
        .add_spell_to_hand_from_oracle(P0, "Visão", true, "Draw two cards.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 1,
        })
        .id();
    for i in 0..6 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, arcanist), "conjura o Arcanist");
    drive_preferring(&mut runner, vision);
    assert_eq!(
        runner.state().objects[&vision].zone,
        Zone::Exile,
        "Visão exilada"
    );
    // CR 302.6: a criatura entrou neste turno; libera o {T} para o teste.
    runner
        .state_mut()
        .objects
        .get_mut(&arcanist)
        .unwrap()
        .summoning_sick = false;
    give_mana(&mut runner, 0, &vec![ManaType::Colorless; mana]);
    let before = hand_size(&runner, P0);
    let ok = runner
        .act(GameAction::ActivateAbility {
            source_id: arcanist,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok();
    if ok {
        drive_preferring(&mut runner, vision);
    }
    (ok, hand_size(&runner, P0).saturating_sub(before))
}

/// CR 107.3c: X é o valor de mana do card exilado (2); pagando {2} a cópia é
/// conjurada e compra dois cards.
#[test]
fn elite_arcanist_x_is_the_exiled_cards_mana_value() {
    assert_eq!(elite_arcanist(2), (true, 2));
}

/// Controle: com só uma mana o custo definido ({2}) não pode ser pago.
#[test]
fn elite_arcanist_cannot_pay_less_than_the_defined_x() {
    let (ok, drawn) = elite_arcanist(1);
    assert!(!ok || drawn == 0);
    assert_eq!(drawn, 0);
}

// ---------------------------------------------------------------------------
// Scythe of the Wretched — "Equipped creature gets +2/+2. / Whenever a creature
// dealt damage by equipped creature this turn dies, return that card to the
// battlefield under your control. Attach this Equipment to that creature. /
// Equip {4}"
// ---------------------------------------------------------------------------

const SCYTHE_OF_THE_WRETCHED: &str = "Equipped creature gets +2/+2.\nWhenever a creature dealt damage by equipped creature this turn dies, return that card to the battlefield under your control. Attach this Equipment to that creature.\nEquip {4}";

/// O 2/4 de P0 ataca (com a Scythe se `equipped`) e é bloqueado por um 2/2 de
/// P1, que morre. Devolve (zona do bloqueador, controlador, a Scythe está nele).
fn scythe_of_the_wretched(equipped: bool) -> (Zone, PlayerId, bool) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let scythe = s
        .add_artifact_from_oracle(P0, "Scythe of the Wretched", SCYTHE_OF_THE_WRETCHED)
        .with_subtypes(vec!["Equipment"])
        .id();
    // 2/4: sem a Scythe, o dano de 2 do bloqueador não o mata (senão o próprio
    // gatilho o devolveria, pois o bloqueador já equipado lhe causou dano).
    let bear = s.add_creature(P0, "Urso", 2, 4).id();
    let blocker = s.add_creature(P1, "Bloqueador", 2, 2).id();
    let mut runner = s.build();
    if equipped {
        engine::game::effects::attach::attach_to(runner.state_mut(), scythe, bear);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    runner
        .declare_blockers(&[(blocker, bear)])
        .expect("bloqueia");
    runner.combat_damage();
    resolve_stack(&mut runner);
    let st = runner.state();
    let obj = &st.objects[&blocker];
    let attached = st.objects[&scythe].attached_to
        == Some(engine::game::game_object::AttachTarget::Object(blocker));
    (obj.zone, obj.controller, attached)
}

/// CR 700.4 + CR 301.5a: o bloqueador morre do dano do criatura equipada e volta
/// sob o controle de P0, já com a Scythe.
#[test]
fn scythe_of_the_wretched_returns_the_creature_its_wielder_killed() {
    assert_eq!(scythe_of_the_wretched(true), (Zone::Battlefield, P0, true));
}

/// Controle: sem a Scythe equipada, o bloqueador morto fica no cemitério.
#[test]
fn scythe_of_the_wretched_unequipped_does_nothing() {
    let (zone, _, attached) = scythe_of_the_wretched(false);
    assert_eq!(zone, Zone::Graveyard);
    assert!(!attached);
}

/// Anuncia a ativação sem conduzir o resto; `false` quando o motor a recusa
/// já no anúncio (custo impagável, habilidade inexistente, nenhum alvo legal).
fn activation_announced(runner: &mut GameRunner, source: ObjectId, ability_index: usize) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index,
            payment_mode: Default::default(),
        })
        .is_ok()
}

// ---------------------------------------------------------------------------
// Aetherflux Conduit — "Whenever you cast a spell, you get an amount of {E}
// equal to the amount of mana spent to cast that spell. / {T}, Pay fifty {E}:
// Draw seven cards. You may cast any number of spells from your hand without
// paying their mana costs."
// ---------------------------------------------------------------------------

const AETHERFLUX_CONDUIT: &str = "Whenever you cast a spell, you get an amount of {E} (energy counters) equal to the amount of mana spent to cast that spell.\n{T}, Pay fifty {E}: Draw seven cards. You may cast any number of spells from your hand without paying their mana costs.";

/// P0 conjura uma mágica de {2}{R} (ou grátis, se `free_spell`); devolve a
/// energia ganha.
fn aetherflux_energy(free_spell: bool) -> u32 {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_artifact_from_oracle(P0, "Aetherflux Conduit", AETHERFLUX_CONDUIT);
    let cost = if free_spell {
        free()
    } else {
        ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        }
    };
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Alento", true, "You gain 1 life.")
        .with_mana_cost(cost)
        .id();
    let mut runner = s.build();
    if !free_spell {
        give_mana(
            &mut runner,
            0,
            &[ManaType::Red, ManaType::Colorless, ManaType::Colorless],
        );
    }
    assert!(try_cast(&mut runner, spell));
    resolve_stack(&mut runner);
    runner.state().players[0].energy
}

/// CR 107.14 + CR 601.2h: três manas gastos na mágica viram três {E}.
#[test]
fn aetherflux_conduit_gives_energy_equal_to_the_mana_spent() {
    assert_eq!(aetherflux_energy(false), 3);
}

/// Controle: uma mágica conjurada sem gastar mana não dá energia.
#[test]
fn aetherflux_conduit_free_spell_gives_no_energy() {
    assert_eq!(aetherflux_energy(true), 0);
}

/// Com `energy` {E}, P0 ativa a segunda habilidade; devolve (aceita, cartas
/// compradas, energia restante).
fn aetherflux_activation(energy: u32) -> (bool, usize, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let conduit = s
        .add_artifact_from_oracle(P0, "Aetherflux Conduit", AETHERFLUX_CONDUIT)
        .id();
    for i in 0..10 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    runner.state_mut().players[0].energy = energy;
    let before = hand_size(&runner, P0);
    let accepted = activation_announced(&mut runner, conduit, 0);
    resolve_stack(&mut runner);
    (
        accepted,
        hand_size(&runner, P0) - before,
        runner.state().players[0].energy,
    )
}

/// CR 107.14: pagando cinquenta {E}, compra sete cartas.
#[test]
fn aetherflux_conduit_pays_fifty_energy_to_draw_seven() {
    assert_eq!(aetherflux_activation(52), (true, 7, 2));
}

/// Controle: com 49 {E} o custo não pode ser pago.
#[test]
fn aetherflux_conduit_cannot_pay_with_forty_nine_energy() {
    let (accepted, drawn, energy) = aetherflux_activation(49);
    assert!(!accepted);
    assert_eq!((drawn, energy), (0, 49));
}

// ---------------------------------------------------------------------------
// Quicksilver Elemental — "{U}: This creature gains all activated abilities of
// target creature until end of turn. / You may spend blue mana as though it
// were mana of any color to pay the activation costs of this creature's
// abilities."
// ---------------------------------------------------------------------------

const QUICKSILVER_ELEMENTAL: &str = "{U}: This creature gains all activated abilities of target creature until end of turn. (If any of the abilities use that creature's name, use this creature's name instead.)\nYou may spend blue mana as though it were mana of any color to pay the activation costs of this creature's abilities.";

/// P1 tem "Atirador" com "{R}: deals 1 damage to any target". Se `copy`, o
/// Elemental ganha as habilidades dele pagando {U}; depois tenta a habilidade
/// ganha pagando com {U}. Devolve (aceita, vida de P1).
fn quicksilver_elemental(copy: bool) -> (bool, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let elemental = s
        .add_creature_from_oracle(P0, "Quicksilver Elemental", 3, 4, QUICKSILVER_ELEMENTAL)
        .id();
    let shooter = s
        .add_creature_from_oracle(
            P1,
            "Atirador",
            1,
            1,
            "{R}: This creature deals 1 damage to any target.",
        )
        .id();
    let mut runner = s.build();
    if copy {
        give_mana(&mut runner, 0, &[ManaType::Blue]);
        runner
            .activate(elemental, 0)
            .target_object(shooter)
            .resolve();
    }
    give_mana(&mut runner, 0, &[ManaType::Blue]);
    let accepted = if copy {
        runner.activate(elemental, 1).target_player(P1).resolve();
        true
    } else {
        activation_announced(&mut runner, elemental, 1)
    };
    resolve_stack(&mut runner);
    (accepted, life(&runner, P1))
}

/// CR 613.1f + CR 609.4b: o Elemental ganha a habilidade do Atirador e a paga
/// com mana azul como se fosse vermelha.
#[test]
fn quicksilver_elemental_borrows_an_ability_and_pays_it_with_blue() {
    assert_eq!(quicksilver_elemental(true), (true, 19));
}

/// Controle: sem copiar, o Elemental não tem segunda habilidade.
#[test]
fn quicksilver_elemental_without_copying_has_no_second_ability() {
    assert_eq!(quicksilver_elemental(false), (false, 20));
}

// ---------------------------------------------------------------------------
// Tamiyo, Compleated Sage — "[−X]: Exile target nonland permanent card with
// mana value X from your graveyard. Create a token that's a copy of that card."
// ---------------------------------------------------------------------------

// A linha da palavra-chave Compleated fica de fora: ela é lida dos dados da
// carta, não do texto de regras.
const TAMIYO_COMPLEATED_SAGE: &str = "[+1]: Tap up to one target artifact or creature. It doesn't untap during its controller's next untap step.\n[−X]: Exile target nonland permanent card with mana value X from your graveyard. Create a token that's a copy of that card.\n[−7]: Create Tamiyo's Notebook, a legendary colorless Book artifact token with \"Spells you cast cost {2} less to cast\" and \"{T}: Draw a card.\"";

/// Um "Urso" de valor de mana 2 está no cemitério de P0; Tamiyo ativa −X com
/// `x`. Devolve (aceita, zona do Urso, há ficha "Urso", lealdade da Tamiyo).
fn tamiyo_minus_x(x: u32) -> (bool, Zone, bool, Option<u32>) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let tamiyo = s
        .add_planeswalker_from_oracle(
            P0,
            "Tamiyo, Compleated Sage",
            "Tamiyo",
            5,
            TAMIYO_COMPLEATED_SAGE,
        )
        .id();
    let bear = s
        .add_creature_to_graveyard(P0, "Urso", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let mut runner = s.build();
    let accepted = runner
        .activate(tamiyo, 1)
        .x(x)
        .target_object(bear)
        .try_resolve()
        .is_ok();
    resolve_stack(&mut runner);
    let st = runner.state();
    let token = st
        .battlefield
        .iter()
        .any(|id| st.objects[id].is_token && st.objects[id].name == "Urso");
    (
        accepted,
        st.objects[&bear].zone,
        token,
        st.objects[&tamiyo].loyalty,
    )
}

/// CR 107.3 + CR 707.2: com X = 2 exila o Urso (valor 2), cria uma cópia dele e
/// a lealdade cai de 5 para 3.
#[test]
fn tamiyo_minus_x_exiles_and_copies_a_card_of_mana_value_x() {
    assert_eq!(tamiyo_minus_x(2), (true, Zone::Exile, true, Some(3)));
}

/// Controle: com X = 3, o Urso de valor 2 não é alvo legal.
#[test]
fn tamiyo_minus_x_rejects_a_card_of_another_mana_value() {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let tamiyo = s
        .add_planeswalker_from_oracle(
            P0,
            "Tamiyo, Compleated Sage",
            "Tamiyo",
            5,
            TAMIYO_COMPLEATED_SAGE,
        )
        .id();
    let bear = s
        .add_creature_to_graveyard(P0, "Urso", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let mut runner = s.build();
    assert!(activation_announced(&mut runner, tamiyo, 1));
    // X = 3 não deixa alvo legal: o Urso tem valor de mana 2.
    let _ = runner.act(GameAction::ChooseX { value: 3 });
    let st = runner.state();
    let needle = format!("{bear:?}");
    assert!(
        !engine::ai_support::legal_actions(st)
            .iter()
            .any(|a| format!("{a:?}").contains(&needle)),
        "o Urso não pode ser alvo com X = 3: {:?}",
        st.waiting_for
    );
    assert_eq!(st.objects[&bear].zone, Zone::Graveyard);
    assert!(!st.battlefield.iter().any(|id| st.objects[id].is_token));
}

// ---------------------------------------------------------------------------
// Monoxa, Midway Manager — "Whenever you roll a 3 or higher, Monoxa gains first
// strike until end of turn. If the roll was 4 or higher, it gains menace until
// end of turn. If the roll was 5 or higher, it gains lifelink until end of
// turn. / {6}: Roll a six-sided die."
// ---------------------------------------------------------------------------

const MONOXA: &str = "Whenever you roll a 3 or higher, Monoxa gains first strike until end of turn. If the roll was 4 or higher, it gains menace until end of turn. If the roll was 5 or higher, it gains lifelink until end of turn.\n{6}: Roll a six-sided die.";

/// CR 706.2 + CR 603.2: o resultado do dado decide cada palavra-chave ganha —
/// iniciativa com 3+, ameaça com 4+, vínculo com a vida com 5+. Testa várias
/// partidas para cobrir resultados altos e baixos.
#[test]
fn monoxa_gains_keywords_by_the_die_result() {
    use engine::types::events::GameEvent;
    use engine::types::keywords::Keyword;
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..24u64 {
        let mut s = GameScenario::new();
        s.at_phase(Phase::PreCombatMain);
        let monoxa = s
            .add_creature_from_oracle(P0, "Monoxa, Midway Manager", 3, 3, MONOXA)
            .id();
        let mut runner = s.build();
        {
            use rand::SeedableRng;
            runner.state_mut().rng = engine::types::game_state::GameRng::seed_from_u64(seed);
        }
        give_mana(&mut runner, 0, &[ManaType::Colorless; 6]);
        let outcome = runner.activate(monoxa, 0).resolve();
        let roll = outcome.events().iter().find_map(|e| match e {
            GameEvent::DieRolled { result, .. } => *result,
            _ => None,
        });
        resolve_stack(&mut runner);
        let r = roll.expect("o dado foi rolado");
        seen.insert(r);
        let me = &runner.state().objects[&monoxa];
        assert_eq!(
            (
                me.has_keyword(&Keyword::FirstStrike),
                me.has_keyword(&Keyword::Menace),
                me.has_keyword(&Keyword::Lifelink),
            ),
            (r >= 3, r >= 4, r >= 5),
            "resultado {r}"
        );
    }
    assert!(
        seen.iter().any(|r| *r < 3) && seen.iter().any(|r| *r >= 5),
        "{seen:?}"
    );
}

// ---------------------------------------------------------------------------
// The Horus Heresy — capítulo I: "For each opponent, gain control of up to one
// target nonlegendary creature that player controls for as long as this Saga
// remains on the battlefield."
// ---------------------------------------------------------------------------

const THE_HORUS_HERESY: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — For each opponent, gain control of up to one target nonlegendary creature that player controls for as long as this Saga remains on the battlefield.\nII — Draw a card for each creature you control but don't own.\nIII — Starting with you, each player chooses a creature. Destroy each creature chosen this way.";

/// P0 conjura a saga mirando a criatura de P1 (lendária se `legendary`); se
/// `saga_leaves`, a saga sai do campo depois. Devolve o controlador final.
fn horus_heresy(legendary: bool, saga_leaves: bool) -> PlayerId {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let saga = s
        .add_spell_to_hand(P0, "The Horus Heresy", false)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .with_mana_cost(free())
        .from_oracle_text(THE_HORUS_HERESY)
        .id();
    let breaker = s
        .add_spell_to_hand_from_oracle(P0, "Rompe", true, "Destroy target enchantment.")
        .with_mana_cost(free())
        .id();
    let theirs = {
        let mut b = s.add_creature(P1, "Capitão", 3, 3);
        if legendary {
            b.as_legendary();
        }
        b.id()
    };
    let mut runner = s.build();
    assert!(try_cast(&mut runner, saga));
    drive_preferring(&mut runner, theirs);
    if saga_leaves {
        runner.cast(breaker).target_object(saga).resolve();
        resolve_stack(&mut runner);
    }
    runner.state().objects[&theirs].controller
}

/// CR 714.2b + CR 611.2b: o capítulo I toma a criatura não lendária do oponente.
#[test]
fn horus_heresy_chapter_one_takes_an_opponents_creature() {
    assert_eq!(horus_heresy(false, false), P0);
}

/// CR 611.2b: o controle dura enquanto a saga estiver no campo.
#[test]
fn horus_heresy_control_ends_when_the_saga_leaves() {
    assert_eq!(horus_heresy(false, true), P1);
}

/// Controle: uma criatura lendária não pode ser o alvo.
#[test]
fn horus_heresy_cannot_take_a_legendary_creature() {
    assert_eq!(horus_heresy(true, false), P1);
}

// ---------------------------------------------------------------------------
// Vault 13: Dweller's Journey — capítulo I: "For each player, exile up to one
// other target enchantment or creature that player controls until this Saga
// leaves the battlefield."
// ---------------------------------------------------------------------------

const VAULT_13: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — For each player, exile up to one other target enchantment or creature that player controls until this Saga leaves the battlefield.\nII — You gain 2 life and scry 2.\nIII — Return two cards exiled with this Saga to the battlefield under their owners' control and put the rest on the bottom of their owners' libraries.";

/// P0 conjura a saga mirando a criatura de P1; se `saga_leaves`, a saga sai do
/// campo depois. Devolve a zona da criatura de P1.
fn vault_13(saga_leaves: bool) -> Zone {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let saga = s
        .add_spell_to_hand(P0, "Vault 13: Dweller's Journey", false)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .with_mana_cost(free())
        .from_oracle_text(VAULT_13)
        .id();
    let breaker = s
        .add_spell_to_hand_from_oracle(P0, "Rompe", true, "Destroy target enchantment.")
        .with_mana_cost(free())
        .id();
    let theirs = s.add_creature(P1, "Saqueador", 3, 3).id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, saga));
    drive_preferring(&mut runner, theirs);
    assert_eq!(runner.state().objects[&theirs].zone, Zone::Exile);
    if saga_leaves {
        runner.cast(breaker).target_object(saga).resolve();
        resolve_stack(&mut runner);
    }
    runner.state().objects[&theirs].zone
}

/// CR 714.2b + CR 610.3a: o capítulo I exila a criatura de P1 enquanto a saga
/// estiver no campo.
#[test]
fn vault_13_chapter_one_exiles_until_the_saga_leaves() {
    assert_eq!(vault_13(false), Zone::Exile);
}

/// CR 610.3a: quando a saga sai do campo, o card exilado volta.
#[test]
fn vault_13_exiled_card_returns_when_the_saga_leaves() {
    assert_eq!(vault_13(true), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Mr. House, President and CEO — "Whenever you roll a 4 or higher, create a
// 3/3 colorless Robot artifact creature token. If you rolled 6 or higher,
// instead create that token and a Treasure token. / {4}, {T}: Roll a six-sided
// die plus an additional six-sided die for each mana from Treasures spent to
// activate this ability."
// ---------------------------------------------------------------------------

const MR_HOUSE: &str = "Whenever you roll a 4 or higher, create a 3/3 colorless Robot artifact creature token. If you rolled 6 or higher, instead create that token and a Treasure token.\n{4}, {T}: Roll a six-sided die plus an additional six-sided die for each mana from Treasures spent to activate this ability.";

/// CR 706.2 + CR 603.2: pagando sem Tesouros rola um dado; com 4+ cria um Robô
/// 3/3, e com 6 cria também um Tesouro. Testa várias partidas.
#[test]
fn mr_house_makes_robots_and_treasure_by_the_die_result() {
    use engine::types::events::GameEvent;
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..30u64 {
        let mut s = GameScenario::new();
        s.at_phase(Phase::PreCombatMain);
        let house = s
            .add_creature_from_oracle(P0, "Mr. House, President and CEO", 0, 4, MR_HOUSE)
            .id();
        let mut runner = s.build();
        {
            use rand::SeedableRng;
            runner.state_mut().rng = engine::types::game_state::GameRng::seed_from_u64(seed);
        }
        give_mana(&mut runner, 0, &[ManaType::Colorless; 4]);
        let outcome = runner.activate(house, 0).resolve();
        let rolls: Vec<u8> = outcome
            .events()
            .iter()
            .filter_map(|e| match e {
                GameEvent::DieRolled { result, .. } => *result,
                _ => None,
            })
            .collect();
        resolve_stack(&mut runner);
        assert_eq!(rolls.len(), 1, "sem Tesouros, um dado só");
        let r = rolls[0];
        seen.insert(r);
        let st = runner.state();
        let tokens = |name: &str| {
            st.battlefield
                .iter()
                .filter(|id| st.objects[*id].is_token && st.objects[*id].name.contains(name))
                .count()
        };
        assert_eq!(
            (tokens("Robot"), tokens("Treasure")),
            (usize::from(r >= 4), usize::from(r >= 6)),
            "resultado {r}"
        );
    }
    assert!(seen.contains(&6) && seen.iter().any(|r| *r < 4), "{seen:?}");
}

// ---------------------------------------------------------------------------
// Sauron, the Necromancer — "Whenever Sauron attacks, exile target creature
// card from your graveyard. Create a tapped and attacking token that's a copy
// of that card, except it's a 3/3 black Wraith with menace. At the beginning
// of the next end step, exile that token unless Sauron is your Ring-bearer."
// ---------------------------------------------------------------------------

const SAURON_THE_NECROMANCER: &str = "Menace\nWhenever Sauron attacks, exile target creature card from your graveyard. Create a tapped and attacking token that's a copy of that card, except it's a 3/3 black Wraith with menace. At the beginning of the next end step, exile that token unless Sauron is your Ring-bearer.";

/// Sauron ataca; o cemitério de P0 tem um "Gigante" 6/6 se `with_card`.
/// Devolve (ficha atacando 3/3 Wraith ao fim do combate, ficha ainda existe
/// depois da etapa final, zona do Gigante).
fn sauron(with_card: bool) -> (bool, bool, Option<Zone>) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let sauron = s
        .add_creature_from_oracle(P0, "Sauron, the Necromancer", 4, 4, SAURON_THE_NECROMANCER)
        .id();
    let giant = with_card.then(|| s.add_creature_to_graveyard(P0, "Gigante", 6, 6).id());
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(sauron, AttackTarget::Player(P1))])
        .expect("ataca");
    if let Some(g) = giant {
        drive_preferring(&mut runner, g);
    } else {
        resolve_stack(&mut runner);
    }
    let token_now = {
        let st = runner.state();
        st.battlefield.iter().any(|id| {
            let o = &st.objects[id];
            o.is_token
                && o.name == "Gigante"
                && o.tapped
                && (o.power, o.toughness) == (Some(3), Some(3))
                && o.card_types.subtypes.iter().any(|t| t == "Wraith")
                && st
                    .combat
                    .as_ref()
                    .is_some_and(|c| c.attackers.iter().any(|a| a.object_id == *id))
        })
    };
    // Passa o combate (sem bloqueios) até a etapa final e resolve o gatilho
    // atrasado.
    for _ in 0..60 {
        let st = runner.state();
        if st.phase == Phase::End && st.stack.is_empty() && st.delayed_triggers.is_empty() {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueios");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let a = engine::ai_support::legal_actions(st)
                    .into_iter()
                    .next()
                    .expect("ação");
                runner.act(a).expect("ação aceita");
            }
        }
    }
    let st = runner.state();
    let token_after = st
        .battlefield
        .iter()
        .any(|id| st.objects[id].is_token && st.objects[id].name == "Gigante");
    (token_now, token_after, giant.map(|g| st.objects[&g].zone))
}

/// CR 508.4 + CR 707.9b + CR 603.7a: a cópia entra virada e atacando como
/// Espectro 3/3; sem Sauron ser o Portador do Anel, é exilada na etapa final.
#[test]
fn sauron_raises_an_attacking_wraith_that_leaves_at_end_step() {
    assert_eq!(sauron(true), (true, false, Some(Zone::Exile)));
}

/// Controle: sem card de criatura no cemitério, nenhuma ficha.
#[test]
fn sauron_without_a_creature_card_raises_nothing() {
    assert_eq!(sauron(false), (false, false, None));
}

// ---------------------------------------------------------------------------
// The Caretaker — "At the beginning of each end step, if you faced a dilemma
// this turn, target opponent exiles cards from the top of their library until
// they exile a nonland card. You may cast that card without paying its mana
// cost."
// ---------------------------------------------------------------------------

const THE_CARETAKER: &str = "Vigilance, ward {2}\nAt the beginning of each end step, if you faced a dilemma this turn, target opponent exiles cards from the top of their library until they exile a nonland card. You may cast that card without paying its mana cost. (You face a dilemma as you choose one or more modes for a spell or ability.)";

/// O topo do grimório de P1 é um terreno e, embaixo, "Presente" ("You gain 4
/// life."). Se `dilemma`, P0 conjura uma mágica modal antes. Devolve (vida de
/// P0, zona do terreno, zona do Presente).
fn the_caretaker(dilemma: bool) -> (i32, Zone, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    // Recém-chegado, para o turno ir direto à etapa final sem ataque.
    s.add_creature_from_oracle(P0, "The Caretaker", 5, 6, THE_CARETAKER)
        .with_summoning_sickness();
    let modal = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Escolha",
            true,
            "Choose one —\n• You gain 1 life.\n• You lose 1 life.",
        )
        .with_mana_cost(free())
        .id();
    let gift = s
        .add_spell_to_library_top(P1, "Presente", true)
        .with_mana_cost(ManaCost::generic(3))
        .from_oracle_text("You gain 4 life.")
        .id();
    let land = s.add_land_to_library_top(P1, "Terreno").id();
    let mut runner = s.build();
    if dilemma {
        runner.cast(modal).modes(&[0]).resolve();
    }
    runner.advance_to_end_step();
    drive_preferring(&mut runner, gift);
    let st = runner.state();
    (
        life(&runner, P0),
        st.objects[&land].zone,
        st.objects[&gift].zone,
    )
}

/// CR 700.2 + CR 603.4: depois de escolher o modo de uma mágica, a etapa final
/// exila o terreno e o Presente de P1; P0 conjura o Presente de graça (1 + 4
/// de vida) e ele vai para o cemitério do dono.
#[test]
fn the_caretaker_casts_the_opponents_first_nonland_card_after_a_dilemma() {
    assert_eq!(the_caretaker(true), (25, Zone::Exile, Zone::Graveyard));
}

/// Controle: sem escolher modos no turno, nada é exilado.
#[test]
fn the_caretaker_without_a_dilemma_does_nothing() {
    assert_eq!(the_caretaker(false), (20, Zone::Library, Zone::Library));
}

/// Recalcula as camadas, para ler força, resistência e palavras-chave depois
/// de mexer no estado direto.
fn flush_layers(runner: &mut GameRunner) {
    let st = runner.state_mut();
    engine::game::layers::mark_layers_full(st);
    engine::game::layers::flush_layers(st);
}

// ---------------------------------------------------------------------------
// Armament of Nyx — "Enchanted creature has double strike as long as it's an
// enchantment. Otherwise, prevent all damage that would be dealt by enchanted
// creature."
// ---------------------------------------------------------------------------

const ARMAMENT_OF_NYX: &str = "Enchant creature\nEnchanted creature has double strike as long as it's an enchantment. Otherwise, prevent all damage that would be dealt by enchanted creature. (A creature with double strike deals both first-strike and regular combat damage.)";

/// A aura encanta um 3/3 (também encantamento se `enchantment`) que ataca sem
/// bloqueio. Devolve a vida de P1.
fn armament_of_nyx(enchantment: bool) -> i32 {
    use engine::game::combat::AttackTarget;
    use engine::types::card_type::CoreType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_enchantment_from_oracle(P0, "Armament of Nyx", ARMAMENT_OF_NYX)
        .with_subtypes(vec!["Aura"])
        .id();
    let host = s.add_creature(P0, "Hoplita", 3, 3).id();
    let mut runner = s.build();
    if enchantment {
        let o = runner.state_mut().objects.get_mut(&host).unwrap();
        o.card_types.core_types.push(CoreType::Enchantment);
        o.base_card_types.core_types.push(CoreType::Enchantment);
    }
    engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
    flush_layers(&mut runner);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(host, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..12 {
        let st = runner.state();
        if st.phase == Phase::EndCombat || st.phase == Phase::PostCombatMain {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueio");
            }
            _ => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
        }
    }
    life(&runner, P1)
}

/// CR 702.4b: sendo encantamento, a criatura tem golpe duplo e causa 6.
#[test]
fn armament_of_nyx_gives_double_strike_to_an_enchantment_creature() {
    assert_eq!(armament_of_nyx(true), 14);
}

/// CR 615.1a: sem ser encantamento, todo dano dela é prevenido.
#[test]
fn armament_of_nyx_prevents_the_damage_of_a_non_enchantment() {
    assert_eq!(armament_of_nyx(false), 20);
}

// ---------------------------------------------------------------------------
// Jhoira's Timebug — "{T}: Choose target permanent you control or suspended
// card you own. If that permanent or card has a time counter on it, you may
// remove a time counter from it or put another time counter on it."
// ---------------------------------------------------------------------------

const JHOIRAS_TIMEBUG: &str = "{T}: Choose target permanent you control or suspended card you own. If that permanent or card has a time counter on it, you may remove a time counter from it or put another time counter on it.";

const SUSPENDED_KNIGHT: &str = "Suspend 3—{1}{W}{W}";

/// P0 ativa o Timebug mirando uma carta suspensa com 3 marcadores de tempo
/// (ou, se `suspended` for falso, um artefato sem marcador). Escolhe o ramo
/// `branch` (0 = remover, 1 = pôr outro). Devolve os marcadores de tempo do
/// alvo e se algum ramo foi oferecido.
fn jhoiras_timebug(suspended: bool, branch: usize) -> (u32, bool) {
    use engine::types::ability::TargetRef;
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bug = s
        .add_creature_from_oracle(P0, "Jhoira's Timebug", 1, 2, JHOIRAS_TIMEBUG)
        .id();
    let target = if suspended {
        let knight = s
            .add_creature_to_exile(P0, "Cavaleiro Suspenso", 2, 2)
            .from_oracle_text_with_keywords(&["Suspend"], SUSPENDED_KNIGHT)
            .id();
        s.with_counter(knight, CounterType::Time, 3);
        knight
    } else {
        s.add_artifact_from_oracle(P0, "Relíquia", "").id()
    };
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: bug,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa o Timebug");
    let mut offered = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(target)),
                    })
                    .expect("alvo legal");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("aceita");
            }
            WaitingFor::ChooseOneOfBranch { .. } => {
                offered = true;
                runner
                    .act(GameAction::ChooseBranch { index: branch })
                    .expect("escolhe o ramo");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("espera inesperada: {other:?}"),
        }
    }
    let time = runner.state().objects[&target]
        .counters
        .get(&CounterType::Time)
        .copied()
        .unwrap_or(0);
    (time, offered)
}

/// CR 702.62a + CR 122.1: a carta suspensa perde um marcador de tempo.
#[test]
fn jhoiras_timebug_removes_a_time_counter_from_a_suspended_card() {
    assert_eq!(jhoiras_timebug(true, 0), (2, true));
}

/// CR 122.1: ou ganha outro marcador de tempo.
#[test]
fn jhoiras_timebug_adds_a_time_counter_to_a_suspended_card() {
    assert_eq!(jhoiras_timebug(true, 1), (4, true));
}

/// Controle (CR 608.2c): sem marcador de tempo no alvo, nada é oferecido.
#[test]
fn jhoiras_timebug_without_a_time_counter_does_nothing() {
    assert_eq!(jhoiras_timebug(false, 0), (0, false));
}

// ---------------------------------------------------------------------------
// Risky Move — "At the beginning of each player's upkeep, that player gains
// control of this enchantment. / When you gain control of this enchantment
// from another player, choose a creature you control and an opponent. Flip a
// coin. If you lose the flip, that opponent gains control of that creature."
// ---------------------------------------------------------------------------

const RISKY_MOVE: &str = "At the beginning of each player's upkeep, that player gains control of this enchantment.\nWhen you gain control of this enchantment from another player, choose a creature you control and an opponent. Flip a coin. If you lose the flip, that opponent gains control of that creature.";

/// P0 controla Risky Move e passa o turno; na manutenção de P1 o controle
/// muda e P1 escolhe seu Lobo. Devolve (controlador do encantamento,
/// controlador do Lobo, P1 ganhou a moeda).
fn risky_move(seed: u64) -> (PlayerId, PlayerId, bool) {
    use engine::types::events::GameEvent;
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    let risky = s
        .add_enchantment_from_oracle(P0, "Risky Move", RISKY_MOVE)
        .id();
    let wolf = s.add_creature(P1, "Lobo", 2, 2).id();
    let mut runner = s.build();
    {
        use rand::SeedableRng;
        runner.state_mut().rng = engine::types::game_state::GameRng::seed_from_u64(seed);
    }
    let mut events = runner.advance_to_phase_collecting_events(Phase::Upkeep);
    for _ in 0..60 {
        let st = runner.state();
        if st.phase != Phase::Upkeep && st.phase != Phase::Untap {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                events.extend(runner.act(GameAction::PassPriority).expect("passa").events);
            }
            _ => {
                let pick = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                events.extend(runner.act(pick).expect("responde").events);
            }
        }
    }
    let won = events
        .iter()
        .find_map(|e| match e {
            GameEvent::CoinFlipped { player_id, won } if *player_id == P1 => Some(*won),
            _ => None,
        })
        .expect("P1 jogou a moeda");
    let st = runner.state();
    (
        st.objects[&risky].controller,
        st.objects[&wolf].controller,
        won,
    )
}

/// CR 603.2 + CR 705.1: na manutenção de P1 o encantamento muda de lado; se P1
/// perde a moeda, P0 ganha o Lobo, e se ganha, o Lobo fica com P1.
#[test]
fn risky_move_changes_hands_and_the_coin_decides_the_creature() {
    let mut outcomes = std::collections::BTreeSet::new();
    for seed in 0..16u64 {
        let (enchantment, wolf, won) = risky_move(seed);
        assert_eq!(enchantment, P1, "seed {seed}");
        assert_eq!(wolf, if won { P1 } else { P0 }, "seed {seed}");
        outcomes.insert(won);
    }
    // Controle: as duas faces da moeda aparecem e só a derrota entrega o Lobo.
    assert_eq!(outcomes.len(), 2, "{outcomes:?}");
}

// ---------------------------------------------------------------------------
// Hazezon, Shaper of Sand — "Desertwalk / You may play Desert lands from your
// graveyard. / Whenever a Desert you control enters, create two 1/1 red,
// green, and white Sand Warrior creature tokens."
// ---------------------------------------------------------------------------

const HAZEZON: &str = "Desertwalk (This creature can't be blocked as long as defending player controls a Desert.)\nYou may play Desert lands from your graveyard.\nWhenever a Desert you control enters, create two 1/1 red, green, and white Sand Warrior creature tokens.";

fn hazezon_scenario(s: &mut GameScenario) -> ObjectId {
    s.add_creature(P0, "Hazezon, Shaper of Sand", 2, 2)
        .from_oracle_text_with_keywords(&["Desertwalk", "Landwalk"], HAZEZON)
        .id()
}

/// Hazezon ataca P1, que tem um Urso e (se `desert`) um Deserto. Devolve se o
/// bloqueio do Urso foi aceito.
fn hazezon_blocked(desert: bool) -> bool {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let hazezon = hazezon_scenario(&mut s);
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    if desert {
        s.add_land(P1, "Deserto").with_subtypes(vec!["Desert"]);
    }
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(hazezon, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
        }
    }
    runner.declare_blockers(&[(bear, hazezon)]).is_ok()
}

/// CR 702.14c: com um Deserto do defensor, Hazezon não pode ser bloqueado.
#[test]
fn hazezon_has_desertwalk() {
    assert!(!hazezon_blocked(true));
}

/// Controle: sem Deserto, o bloqueio é legal.
#[test]
fn hazezon_can_be_blocked_without_a_desert() {
    assert!(hazezon_blocked(false));
}

/// P0 joga do cemitério um terreno (Deserto se `desert`). Devolve se a jogada
/// foi aceita e quantas fichas Sand Warrior P0 tem depois.
fn hazezon_plays_from_graveyard(desert: bool) -> (bool, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    hazezon_scenario(&mut s);
    let land = if desert {
        s.add_land_to_graveyard(P0, "Deserto")
            .with_subtypes(vec!["Desert"])
            .id()
    } else {
        s.add_land_to_graveyard(P0, "Ermo").id()
    };
    let mut runner = s.build();
    let card_id = runner.state().objects[&land].card_id;
    let played = runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .is_ok();
    resolve_stack(&mut runner);
    let warriors = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[*id].name.contains("Sand Warrior"))
        .count();
    (played, warriors)
}

/// CR 305.2 + CR 603.2: jogar o Deserto do cemitério é a jogada de terreno do
/// turno, e a entrada dele cria dois Sand Warriors.
#[test]
fn hazezon_plays_a_desert_from_the_graveyard_and_makes_two_warriors() {
    assert_eq!(hazezon_plays_from_graveyard(true), (true, 2));
}

/// Controle: um terreno que não é Deserto não pode ser jogado do cemitério.
#[test]
fn hazezon_does_not_play_other_lands_from_the_graveyard() {
    assert_eq!(hazezon_plays_from_graveyard(false), (false, 0));
}

// ---------------------------------------------------------------------------
// Library of Lat-Nam — "An opponent chooses one — • You draw three cards at
// the beginning of the next turn's upkeep. • You search your library for a
// card, put that card into your hand, then shuffle."
// ---------------------------------------------------------------------------

const LIBRARY_OF_LAT_NAM: &str = "An opponent chooses one —\n• You draw three cards at the beginning of the next turn's upkeep.\n• You search your library for a card, put that card into your hand, then shuffle.";

/// P0 conjura Library of Lat-Nam e P1 escolhe o modo `mode`. Devolve (quem
/// escolheu, mão de P0 logo após a resolução, mão de P0 na manutenção do
/// turno seguinte, o Grimório Alvo está na mão de P0).
fn library_of_lat_nam(mode: usize) -> (PlayerId, usize, usize, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    let wanted = s.add_card_to_library_top(P0, "Grimório Alvo");
    let library = s
        .add_spell_to_hand(P0, "Library of Lat-Nam", false)
        .with_mana_cost(free())
        .from_oracle_text(LIBRARY_OF_LAT_NAM)
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, library), "conjura");
    let mut chooser = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ModeChoice { player, .. } => {
                chooser = Some(player);
                runner
                    .act(GameAction::SelectModes {
                        indices: vec![mode],
                    })
                    .expect("escolhe o modo");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let needle = format!("{wanted:?}");
                let pick = actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&needle))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
    let after = hand_size(&runner, P0);
    let has_wanted = runner.state().players[0].hand.contains(&wanted);
    runner.advance_to_upkeep();
    resolve_stack(&mut runner);
    let upkeep = hand_size(&runner, P0);
    (
        chooser.expect("houve escolha de modo"),
        after,
        upkeep,
        has_wanted,
    )
}

/// CR 700.2 + CR 603.7: o oponente escolhe o primeiro modo; P0 compra três na
/// manutenção do turno seguinte.
#[test]
fn library_of_lat_nam_opponent_picks_the_delayed_draw() {
    assert_eq!(library_of_lat_nam(0), (P1, 0, 3, false));
}

/// CR 701.23a: com o segundo modo, P0 busca o card na hora e não compra depois.
#[test]
fn library_of_lat_nam_opponent_picks_the_tutor() {
    assert_eq!(library_of_lat_nam(1), (P1, 1, 1, true));
}

// ---------------------------------------------------------------------------
// Flowering Lumberknot — "This creature can't attack or block unless it's
// paired with a creature with soulbond."
// ---------------------------------------------------------------------------

const FLOWERING_LUMBERKNOT: &str =
    "This creature can't attack or block unless it's paired with a creature with soulbond.";

const SOULBOND_PARTNER: &str = "Soulbond (You may pair this creature with another unpaired creature when either enters. They remain paired for as long as you control both of them.)\nAs long as this creature is paired with another creature, both creatures have flying.";

/// P0 tem Lumberknot; se `pair`, conjura antes uma criatura com soulbond e a
/// pareia com ele. Devolve (Lumberknot está pareado, o ataque foi aceito).
fn flowering_lumberknot(pair: bool) -> (bool, bool) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let knot = s
        .add_creature_from_oracle(P0, "Flowering Lumberknot", 5, 5, FLOWERING_LUMBERKNOT)
        .id();
    let partner = s
        .add_creature_to_hand(P0, "Asa Parceira", 2, 2)
        .with_mana_cost(free())
        .from_oracle_text_with_keywords(&["Soulbond"], SOULBOND_PARTNER)
        .id();
    let mut runner = s.build();
    if pair {
        assert!(try_cast(&mut runner, partner), "conjura a parceira");
        drive_preferring(&mut runner, knot);
    }
    let paired = runner.state().objects[&knot].paired_with.is_some();
    runner.advance_to_combat();
    let attacked = runner
        .declare_attackers(&[(knot, AttackTarget::Player(P1))])
        .is_ok();
    (paired, attacked)
}

/// CR 702.95b: pareado com uma criatura de soulbond, Lumberknot ataca.
#[test]
fn flowering_lumberknot_attacks_when_paired_with_a_soulbond_creature() {
    assert_eq!(flowering_lumberknot(true), (true, true));
}

/// Controle: sem par, não pode atacar.
#[test]
fn flowering_lumberknot_cannot_attack_unpaired() {
    assert_eq!(flowering_lumberknot(false), (false, false));
}

// ---------------------------------------------------------------------------
// Suspend Aggression — "Exile target nonland permanent and the top card of
// your library. For each of those cards, its owner may play it until the end of
// their next turn."
// ---------------------------------------------------------------------------

const SUSPEND_AGGRESSION: &str = "Exile target nonland permanent and the top card of your library. For each of those cards, its owner may play it until the end of their next turn.";

fn next_main_phase(runner: &mut GameRunner) {
    // CR 508.1: a creature on the active player's side surfaces the
    // declare-attackers prompt; declare no attacks and keep advancing.
    for _ in 0..4 {
        runner.advance_to_end_step();
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            runner.declare_attackers(&[]).expect("sem ataques");
            continue;
        }
        break;
    }
    runner.advance_to_phase(Phase::PreCombatMain);
}

/// Returns (P0 could cast the opponent's card, P0's top card zone after casting
/// it, rival's zone at the end, active player when the rival was tried).
fn suspend_aggression(wait_extra_turn: bool) -> (bool, Zone, Zone, PlayerId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand(P0, "Suspend Aggression", true)
        .with_mana_cost(free())
        .from_oracle_text(SUSPEND_AGGRESSION)
        .id();
    let rival = s
        .add_creature(P1, "Urso Rival", 2, 2)
        .with_mana_cost(free())
        .id();
    for i in 0..6 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let top = s
        .add_creature_to_library_top(P0, "Topo", 1, 1)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Suspend Aggression");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(rival)),
                    })
                    .expect("alvo legal");
            }
            _ => break,
        }
    }
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&rival].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&top].zone, Zone::Exile);
    // CR 108.3: only the card's owner gets the permission.
    let p0_cast_theirs = try_cast(&mut runner, rival);
    assert!(try_cast(&mut runner, top), "P0 joga o card do topo exilado");
    resolve_stack(&mut runner);
    let top_zone = runner.state().objects[&top].zone;
    // CR 500.1: advance to P1's first (or second) main phase after the cast.
    let wanted = if wait_extra_turn { 2 } else { 1 };
    let mut p1_turns = 0;
    for _ in 0..8 {
        next_main_phase(&mut runner);
        if runner.state().active_player == P1 {
            p1_turns += 1;
            if p1_turns == wanted {
                break;
            }
        }
    }
    let active = runner.state().active_player;
    if try_cast(&mut runner, rival) {
        resolve_stack(&mut runner);
    }
    (
        p0_cast_theirs,
        top_zone,
        runner.state().objects[&rival].zone,
        active,
    )
}

/// CR 611.2a + CR 514.2: the opponent plays its exiled permanent on its next
/// turn; P0 plays its own top card; neither can play the other's card.
#[test]
fn suspend_aggression_each_owner_plays_their_exiled_card() {
    assert_eq!(
        suspend_aggression(false),
        (false, Zone::Battlefield, Zone::Battlefield, P1)
    );
}

/// CR 611.2a: the permission ends with the owner's next turn.
#[test]
fn suspend_aggression_permission_expires_after_the_owners_next_turn() {
    assert_eq!(
        suspend_aggression(true),
        (false, Zone::Battlefield, Zone::Exile, P1)
    );
}

// ---------------------------------------------------------------------------
// Donna Noble — "Soulbond / Whenever Donna Noble or a creature it's paired
// with is dealt damage, Donna Noble deals that much damage to target
// opponent."
// ---------------------------------------------------------------------------

const DONNA_NOBLE: &str = "Soulbond (You may pair this creature with another unpaired creature when either enters. They remain paired for as long as you control both of them.)\nWhenever Donna Noble or a creature it's paired with is dealt damage, Donna Noble deals that much damage to target opponent.\nDoctor's companion (You can have two commanders if the other is the Doctor.)";

/// Returns (Donna paired, P1's life) after a 2-damage spell hits Donna or the
/// other creature.
fn donna_noble(pair: bool, hit_donna: bool) -> (bool, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let donna = s
        .add_creature_from_oracle(P0, "Donna Noble", 2, 4, DONNA_NOBLE)
        .id();
    let partner = s
        .add_creature_to_hand(P0, "Asa Parceira", 2, 4)
        .with_mana_cost(free())
        .from_oracle_text_with_keywords(&["Soulbond"], SOULBOND_PARTNER)
        .id();
    let bolt = s
        .add_spell_to_hand(P0, "Faísca Dupla", true)
        .with_mana_cost(free())
        .from_oracle_text("This spell deals 2 damage to target creature.")
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, partner), "conjura a outra criatura");
    if pair {
        drive_preferring(&mut runner, donna);
    } else {
        resolve_stack_declining(&mut runner);
    }
    let paired = runner.state().objects[&donna].paired_with == Some(partner);
    let victim = if hit_donna { donna } else { partner };
    assert!(try_cast(&mut runner, bolt), "conjura a Faísca");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(victim)),
            },
            WaitingFor::TriggerTargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    (paired, life(&runner, P1))
}

/// Resolve the stack declining every optional choice (the soulbond pairing).
fn resolve_stack_declining(runner: &mut GameRunner) {
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: false })
                    .expect("recusa");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
}

/// CR 702.95b + CR 120.3: damage to Donna's pair partner makes Donna deal that
/// much damage to the opponent.
#[test]
fn donna_noble_redirects_damage_dealt_to_her_partner() {
    assert_eq!(donna_noble(true, false), (true, 18));
}

/// CR 603.2: Donna herself being dealt damage triggers even while unpaired.
#[test]
fn donna_noble_triggers_on_her_own_damage_unpaired() {
    assert_eq!(donna_noble(false, true), (false, 18));
}

/// Control: an unpaired creature being dealt damage does not trigger Donna.
#[test]
fn donna_noble_ignores_damage_to_an_unpaired_creature() {
    assert_eq!(donna_noble(false, false), (false, 20));
}

// ---------------------------------------------------------------------------
// Discerning Financier — "{2}{W}: Choose another player. That player gains
// control of target Treasure you control. You draw a card."
// ---------------------------------------------------------------------------

const DISCERNING_FINANCIER: &str = "At the beginning of your upkeep, if an opponent controls more lands than you, create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")\n{2}{W}: Choose another player. That player gains control of target Treasure you control. You draw a card.";

/// Activates the gift ability with `ability_text` and returns (the player
/// options offered, the Treasure's controller, cards drawn).
fn discerning_financier(oracle: &str) -> (Vec<String>, PlayerId, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let financier = s
        .add_creature_from_oracle(P0, "Discerning Financier", 2, 3, oracle)
        .id();
    let treasure = s
        .add_artifact_from_oracle(
            P0,
            "Treasure",
            "{T}, Sacrifice this artifact: Add one mana of any color.",
        )
        .with_subtypes(vec!["Treasure"])
        .id();
    for i in 0..3 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[ManaType::White, ManaType::Colorless, ManaType::Colorless],
    );
    let before = hand_size(&runner, P0);
    runner
        .act(GameAction::ActivateAbility {
            source_id: financier,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa a habilidade");
    let mut offered = Vec::new();
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(treasure)),
            },
            WaitingFor::NamedChoice { options, .. } => {
                offered = options.clone();
                GameAction::ChooseOption {
                    choice: options.last().cloned().expect("há um jogador"),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    (
        offered,
        runner.state().objects[&treasure].controller,
        hand_size(&runner, P0) - before,
    )
}

/// CR 102.1 + CR 608.2d: "another player" offers only the other player; that
/// player gains control of the Treasure and the controller draws.
#[test]
fn discerning_financier_gives_the_treasure_to_another_player() {
    assert_eq!(
        discerning_financier(DISCERNING_FINANCIER),
        (vec!["1".to_string()], P1, 1)
    );
}

/// Control: "choose a player" offers both players, the controller included.
#[test]
fn choose_a_player_still_offers_the_controller() {
    let any_player = DISCERNING_FINANCIER.replace("Choose another player", "Choose a player");
    let (offered, _, drawn) = discerning_financier(&any_player);
    assert_eq!(
        (offered, drawn),
        (vec!["0".to_string(), "1".to_string()], 1)
    );
}

// ---------------------------------------------------------------------------
// Goblin Festival — "{2}: This enchantment deals 1 damage to any target. Flip
// a coin. If you lose the flip, choose one of your opponents. That player
// gains control of this enchantment."
// ---------------------------------------------------------------------------

const GOBLIN_FESTIVAL: &str = "{2}: This enchantment deals 1 damage to any target. Flip a coin. If you lose the flip, choose one of your opponents. That player gains control of this enchantment.";

/// Activates the ability aimed at P1 with the RNG seeded by `seed`. Returns
/// (coin results, the enchantment's controller, P1 life).
fn goblin_festival(oracle: &str, seed: u64) -> (Vec<bool>, PlayerId, i32) {
    use engine::types::events::GameEvent;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let festival = s
        .add_enchantment_from_oracle(P0, "Goblin Festival", oracle)
        .id();
    let mut runner = s.build();
    runner.state_mut().rng = engine::types::game_state::GameRng::seed_from_u64(seed);
    give_mana(&mut runner, 0, &[ManaType::Colorless, ManaType::Colorless]);
    let mut flips = Vec::new();
    let result = runner
        .act(GameAction::ActivateAbility {
            source_id: festival,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa a habilidade");
    let mut events = result.events;
    for _ in 0..40 {
        for e in &events {
            if let GameEvent::CoinFlipped { won, .. } = e {
                flips.push(*won);
            }
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::NamedChoice { options, .. } => GameAction::ChooseOption {
                choice: options.first().cloned().expect("há um oponente"),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        events = runner.act(action).expect("ação aceita").events;
    }
    (
        flips,
        runner.state().objects[&festival].controller,
        life(&runner, P1),
    )
}

/// CR 705.1 + CR 608.2d: on a lost flip the controller chooses one of their
/// opponents, who gains control of the enchantment; on a won flip it stays.
#[test]
fn goblin_festival_lost_flip_hands_the_enchantment_to_an_opponent() {
    let mut seen = (false, false);
    for seed in 0..16u64 {
        let (flips, controller, p1_life) = goblin_festival(GOBLIN_FESTIVAL, seed);
        assert_eq!(flips.len(), 1, "seed {seed}");
        assert_eq!(p1_life, 19, "seed {seed}: the 1 damage resolves first");
        if flips[0] {
            seen.0 = true;
            assert_eq!(controller, P0, "seed {seed}: a won flip keeps it");
        } else {
            seen.1 = true;
            assert_eq!(controller, P1, "seed {seed}: a lost flip hands it over");
        }
    }
    assert_eq!(seen, (true, true), "the seeds cover both outcomes");
}

/// Control: without the hand-over sentence a lost flip changes nothing.
#[test]
fn goblin_festival_without_the_hand_over_keeps_control() {
    let ping = "{2}: This enchantment deals 1 damage to any target. Flip a coin.";
    for seed in 0..8u64 {
        let (flips, controller, p1_life) = goblin_festival(ping, seed);
        assert_eq!(
            (flips.len(), controller, p1_life),
            (1, P0, 19),
            "seed {seed}"
        );
    }
}

// ---------------------------------------------------------------------------
// Primeval Spawn — "If this creature would enter and it wasn't cast or no mana
// was spent to cast it, exile it instead. / Vigilance, trample, lifelink /
// When this creature leaves the battlefield, exile the top ten cards of your
// library. You may cast any number of spells with total mana value 10 or less
// from among them without paying their mana costs."
// ---------------------------------------------------------------------------

const PRIMEVAL_SPAWN: &str = "If this creature would enter and it wasn't cast or no mana was spent to cast it, exile it instead.\nVigilance, trample, lifelink\nWhen this creature leaves the battlefield, exile the top ten cards of your library. You may cast any number of spells with total mana value 10 or less from among them without paying their mana costs.";

#[derive(Clone, Copy)]
enum SpawnEntry {
    /// Cast from hand paying two mana.
    PaidCast,
    /// Cast from hand with a cost of zero: cast, but no mana spent.
    FreeCast,
    /// Returned from the graveyard by a spell: never cast.
    Reanimated,
}

/// Returns the zone Primeval Spawn ends up in after `entry`.
fn primeval_spawn(oracle: &str, entry: SpawnEntry) -> Zone {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let keywords = ["Vigilance", "Trample", "Lifelink"];
    let spawn = match entry {
        SpawnEntry::PaidCast | SpawnEntry::FreeCast => {
            let generic = if matches!(entry, SpawnEntry::PaidCast) {
                2
            } else {
                0
            };
            s.add_creature_to_hand(P0, "Primeval Spawn", 10, 10)
                .with_mana_cost(ManaCost::Cost {
                    shards: vec![],
                    generic,
                })
                .from_oracle_text_with_keywords(&keywords, oracle)
                .id()
        }
        SpawnEntry::Reanimated => s
            .add_creature_to_graveyard(P0, "Primeval Spawn", 10, 10)
            .from_oracle_text_with_keywords(&keywords, oracle)
            .id(),
    };
    let raise = s
        .add_spell_to_hand(P0, "Reanimar", false)
        .with_mana_cost(free())
        .from_oracle_text("Return target creature card from your graveyard to the battlefield.")
        .id();
    for i in 0..12 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    match entry {
        SpawnEntry::PaidCast => {
            give_mana(&mut runner, 0, &[ManaType::Colorless, ManaType::Colorless]);
            assert!(try_cast(&mut runner, spawn), "conjura o Spawn pagando");
        }
        SpawnEntry::FreeCast => assert!(try_cast(&mut runner, spawn), "conjura o Spawn de graça"),
        SpawnEntry::Reanimated => assert!(try_cast(&mut runner, raise), "conjura o Reanimar"),
    }
    drive_preferring(&mut runner, spawn);
    runner.state().objects[&spawn].zone
}

/// CR 614.12 + CR 614.1a: the Spawn's own replacement exiles it unless it was
/// cast with mana spent — a reanimated Spawn and a Spawn cast for no mana are
/// exiled; a Spawn cast by paying mana enters.
#[test]
fn primeval_spawn_is_exiled_unless_cast_with_mana() {
    assert_eq!(
        primeval_spawn(PRIMEVAL_SPAWN, SpawnEntry::PaidCast),
        Zone::Battlefield
    );
    assert_eq!(
        primeval_spawn(PRIMEVAL_SPAWN, SpawnEntry::FreeCast),
        Zone::Exile
    );
    assert_eq!(
        primeval_spawn(PRIMEVAL_SPAWN, SpawnEntry::Reanimated),
        Zone::Exile
    );
}

/// Control: without the replacement line a reanimated creature stays.
#[test]
fn reanimated_creature_without_the_replacement_stays() {
    let plain = PRIMEVAL_SPAWN
        .split_once('\n')
        .map(|(_, rest)| rest)
        .expect("tem mais de uma linha");
    assert_eq!(
        primeval_spawn(plain, SpawnEntry::Reanimated),
        Zone::Battlefield
    );
}

/// CR 603.6c + CR 603.10a: when the Spawn leaves the battlefield its
/// controller exiles the top ten cards and may cast spells among them with
/// total mana value 10 or less for free.
#[test]
fn primeval_spawn_leaving_exiles_ten_and_casts_from_them() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spawn = s
        .add_creature_from_oracle(P0, "Primeval Spawn", 10, 10, PRIMEVAL_SPAWN)
        .id();
    let kill = s
        .add_spell_to_hand(P0, "Destruir", true)
        .with_mana_cost(free())
        .from_oracle_text("Destroy target creature.")
        .id();
    for i in 0..10 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let gift = s
        .add_spell_to_library_top(P0, "Presente", false)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 3,
        })
        .from_oracle_text("You gain 5 life.")
        .id();
    for i in 0..9 {
        s.add_card_to_library_top(P0, &format!("Topo {i}"));
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, kill), "conjura o Destruir");
    drive_preferring(&mut runner, gift);
    let exiled_named = |runner: &GameRunner, prefix: &str| {
        runner
            .state()
            .exile
            .iter()
            .filter(|id| runner.state().objects[id].name.starts_with(prefix))
            .count()
    };
    assert_eq!(runner.state().objects[&spawn].zone, Zone::Graveyard);
    assert_eq!(
        exiled_named(&runner, "Topo"),
        9,
        "os nove de cima vão ao exílio"
    );
    assert_eq!(
        runner.state().objects[&gift].zone,
        Zone::Graveyard,
        "o décimo card foi conjurado de graça"
    );
    assert_eq!(life(&runner, P0), 25);
}

// ---------------------------------------------------------------------------
// Void — "Choose a number. Destroy all artifacts and creatures with mana value
// equal to that number. Then target player reveals their hand and discards all
// nonland cards with mana value equal to the number." (CR 608.2c + CR 202.3)
// ---------------------------------------------------------------------------

const VOID: &str = "Choose a number. Destroy all artifacts and creatures with mana value equal to that number. Then target player reveals their hand and discards all nonland cards with mana value equal to the number.";

fn generic(n: u32) -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: n,
    }
}

/// P1 tem em jogo criaturas de valor 2 e 3 e um artefato de valor 2; na mão,
/// mágicas de valor 2 e 3 e um terreno. P0 conjura `text` mirando P1 e escolhe
/// `number`. Devolve (zonas: criatura 2, criatura 3, artefato 2, mágica 2,
/// mágica 3, terreno).
fn void_resolves(text: &str, number: &str) -> [Zone; 6] {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let void = s
        .add_spell_to_hand_from_oracle(P0, "Void", false, text)
        .with_mana_cost(free())
        .id();
    let bear = s
        .add_creature_from_oracle(P1, "Urso", 2, 2, "")
        .with_mana_cost(generic(2))
        .id();
    let ogre = s
        .add_creature_from_oracle(P1, "Ogro", 3, 3, "")
        .with_mana_cost(generic(3))
        .id();
    let relic = s
        .add_artifact_from_oracle(P1, "Relíquia", "")
        .with_mana_cost(generic(2))
        .id();
    let two = s
        .add_spell_to_hand(P1, "Dois", true)
        .with_mana_cost(generic(2))
        .id();
    let three = s
        .add_spell_to_hand(P1, "Três", true)
        .with_mana_cost(generic(3))
        .id();
    let land = s.add_land_to_hand(P1, "Pântano").id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, void), "conjura a Void");
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            // CR 608.2d: an open number choice has no option list to enumerate;
            // the chosen number is answered directly.
            WaitingFor::NamedChoice { .. } => {
                runner
                    .act(GameAction::ChooseOption {
                        choice: number.to_string(),
                    })
                    .expect("escolhe o número");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = actions
                    .iter()
                    .find(|a| matches!(a, GameAction::ChooseOption { choice } if choice == number))
                    .or_else(|| {
                        actions
                            .iter()
                            .find(|a| format!("{a:?}").contains("Player(PlayerId(1))"))
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    [
        zone(bear),
        zone(ogre),
        zone(relic),
        zone(two),
        zone(three),
        zone(land),
    ]
}

/// CR 608.2c: o número escolhido vale para as duas instruções seguintes.
#[test]
fn void_destroys_and_discards_only_the_chosen_mana_value() {
    assert_eq!(
        void_resolves(VOID, "2"),
        [
            Zone::Graveyard,
            Zone::Battlefield,
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Hand,
            Zone::Hand,
        ]
    );
}

/// Controle: escolher 3 troca o que sai, e o terreno nunca é descartado.
#[test]
fn void_with_another_number_hits_the_other_cards() {
    assert_eq!(
        void_resolves(VOID, "3"),
        [
            Zone::Battlefield,
            Zone::Graveyard,
            Zone::Battlefield,
            Zone::Hand,
            Zone::Graveyard,
            Zone::Hand,
        ]
    );
}

// ---------------------------------------------------------------------------
// Visions of Phyrexia — "At the beginning of your upkeep, exile the top card of
// your library. You may play that card this turn. At the beginning of your end
// step, if you didn't play a card from exile this turn, create a tapped
// Powerstone token." (CR 601.1a + CR 305.1)
// ---------------------------------------------------------------------------

const VISIONS_OF_PHYREXIA: &str = "At the beginning of your upkeep, exile the top card of your library. You may play that card this turn.\nAt the beginning of your end step, if you didn't play a card from exile this turn, create a tapped Powerstone token. (It's an artifact with \"{T}: Add {C}. This mana can't be spent to cast a nonartifact spell.\")";

/// Turno de P0 desde o desvirar; o topo do grimório é um "Pântano". Se
/// `play_it`, P0 joga o terreno exilado. Devolve (zona do Pântano, fichas
/// Powerstone viradas ao fim do turno).
fn visions_of_phyrexia(play_it: bool) -> (Zone, usize) {
    use engine::types::identifiers::CardId;
    let mut s = GameScenario::new();
    s.at_phase(Phase::Untap);
    s.with_library_top(P0, &["Filler", "Filler", "Filler"]);
    let swamp = s.add_land_to_library_top(P0, "Pântano").id();
    s.add_enchantment_from_oracle(P0, "Visions of Phyrexia", VISIONS_OF_PHYREXIA);
    let mut runner = s.build();
    runner.advance_to_phase(Phase::PreCombatMain);
    resolve_stack(&mut runner);
    assert_eq!(
        runner.state().objects[&swamp].zone,
        Zone::Exile,
        "reach guard"
    );
    if play_it {
        let card_id: CardId = runner.state().objects[&swamp].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: swamp,
                card_id,
            })
            .expect("joga o terreno do exílio");
    }
    runner.advance_to_end_step();
    resolve_stack(&mut runner);
    let st = runner.state();
    let tokens = st
        .battlefield
        .iter()
        .filter(|id| {
            let o = &st.objects[*id];
            o.is_token && o.name == "Powerstone" && o.tapped
        })
        .count();
    (st.objects[&swamp].zone, tokens)
}

/// CR 601.1a: sem jogar nada do exílio, a etapa final cria a Powerstone virada.
#[test]
fn visions_of_phyrexia_makes_a_powerstone_when_nothing_was_played_from_exile() {
    assert_eq!(visions_of_phyrexia(false), (Zone::Exile, 1));
}

/// Controle: jogar o terreno exilado conta como jogar um card do exílio.
#[test]
fn visions_of_phyrexia_playing_the_exiled_land_skips_the_powerstone() {
    assert_eq!(visions_of_phyrexia(true), (Zone::Battlefield, 0));
}

// ---------------------------------------------------------------------------
// Gate to the Aether — "At the beginning of each player's upkeep, that player
// reveals the top card of their library. If it's an artifact, creature,
// enchantment, or land card, the player may put it onto the battlefield."
// ---------------------------------------------------------------------------

const GATE_TO_THE_AETHER: &str = "At the beginning of each player's upkeep, that player reveals the top card of their library. If it's an artifact, creature, enchantment, or land card, the player may put it onto the battlefield.";

/// O Gate é de P1; na manutenção de P0, P0 revela o topo do próprio grimório
/// (uma criatura, ou uma mágica instantânea quando `!creature_on_top`). Devolve
/// (zona da carta do topo, controlador dela).
fn gate_to_the_aether(creature_on_top: bool) -> (Zone, PlayerId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::Untap);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.add_artifact_from_oracle(P1, "Gate to the Aether", GATE_TO_THE_AETHER);
    let top = if creature_on_top {
        s.add_creature_to_library_top(P0, "Dragão", 5, 5).id()
    } else {
        s.add_spell_to_library_top(P0, "Raio", true).id()
    };
    let mut runner = s.build();
    runner.pass_both_players();
    drive_preferring(&mut runner, top);
    let o = &runner.state().objects[&top];
    (o.zone, o.controller)
}

/// CR 205.2a + CR 608.2c: a criatura revelada satisfaz a lista "artifact,
/// creature, enchantment, or land" e entra sob o controle de quem a revelou.
#[test]
fn gate_to_the_aether_puts_a_revealed_creature_onto_the_battlefield() {
    assert_eq!(gate_to_the_aether(true), (Zone::Battlefield, P0));
}

/// Controle: uma mágica instantânea revelada não está na lista e fica no topo.
#[test]
fn gate_to_the_aether_leaves_a_revealed_instant_on_top() {
    assert_eq!(gate_to_the_aether(false), (Zone::Library, P0));
}

// ---------------------------------------------------------------------------
// Cephalid Illusionist — "{2}{U}, {T}: Prevent all combat damage that would be
// dealt to and dealt by target creature you control this turn."
// (CR 601.2c + CR 608.2c + CR 615.1a)
// ---------------------------------------------------------------------------

const CEPHALID_ILLUSIONIST: &str = "Whenever this creature becomes the target of a spell or ability, mill three cards.\n{2}{U}, {T}: Prevent all combat damage that would be dealt to and dealt by target creature you control this turn.";

/// P0 ativa o Cephalid mirando o "Guerreiro" 3/3 (`shield_warrior`) ou o
/// próprio Cephalid. O Guerreiro ataca e o "Ogro" 3/3 de P1 bloqueia.
/// Devolve (zona do Guerreiro, zona do Ogro).
fn cephalid_illusionist(shield_warrior: bool) -> (Zone, Zone) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let cephalid = s
        .add_creature_from_oracle(P0, "Cephalid Illusionist", 1, 1, CEPHALID_ILLUSIONIST)
        .id();
    let warrior = s.add_creature_from_oracle(P0, "Guerreiro", 3, 3, "").id();
    let ogre = s.add_creature_from_oracle(P1, "Ogro", 3, 3, "").id();
    for _ in 0..3 {
        s.add_card_to_library_top(P0, "Ilha");
    }
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[ManaType::Blue, ManaType::Blue, ManaType::Blue],
    );
    runner
        .act(GameAction::ActivateAbility {
            source_id: cephalid,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa o Cephalid");
    drive_preferring(&mut runner, if shield_warrior { warrior } else { cephalid });
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(warrior, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..40 {
        let st = runner.state();
        if st.phase == Phase::EndCombat || st.phase == Phase::PostCombatMain {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .declare_blockers(&[(ogre, warrior)])
                    .expect("bloqueia");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let a = engine::ai_support::legal_actions(st)
                    .into_iter()
                    .next()
                    .expect("ação");
                runner.act(a).expect("ação aceita");
            }
        }
    }
    let st = runner.state();
    (st.objects[&warrior].zone, st.objects[&ogre].zone)
}

/// CR 615.1a: o Guerreiro não recebe nem causa dano de combate; os dois vivem.
#[test]
fn cephalid_illusionist_shields_both_directions_of_the_chosen_creature() {
    assert_eq!(
        cephalid_illusionist(true),
        (Zone::Battlefield, Zone::Battlefield)
    );
}

/// Controle: protegendo o próprio Cephalid, Guerreiro e Ogro trocam dano e morrem.
#[test]
fn cephalid_illusionist_on_another_creature_leaves_the_trade_alone() {
    assert_eq!(
        cephalid_illusionist(false),
        (Zone::Graveyard, Zone::Graveyard)
    );
}

// ---------------------------------------------------------------------------
// Overencumbered — "At the beginning of combat on enchanted opponent's turn,
// that player may pay {1} for each artifact they control. If they don't,
// creatures can't attack this combat."
// ---------------------------------------------------------------------------

const OVERENCUMBERED: &str = "Enchant opponent\nWhen this Aura enters, enchanted opponent creates a Clue token, a Food token, and a Junk token.\nAt the beginning of combat on enchanted opponent's turn, that player may pay {1} for each artifact they control. If they don't, creatures can't attack this combat.";

/// A Aura é de P1 e encanta P0, que controla três artefatos, um Urso e
/// `lands` Planícies desviradas. No início do combate de P0 ele aceita pagar o
/// que puder. Devolve (o ataque do Urso foi aceito, Planícies viradas).
fn overencumbered(lands: usize) -> (bool, usize) {
    use engine::game::combat::AttackTarget;
    use engine::game::effects::attach::attach_to_player;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_enchantment_from_oracle(P1, "Overencumbered", OVERENCUMBERED)
        .with_subtypes(vec!["Aura"])
        .id();
    for name in ["Pista", "Comida", "Sucata"] {
        s.add_artifact_from_oracle(P0, name, "");
    }
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let plains: Vec<ObjectId> = (0..lands)
        .map(|_| s.add_basic_land(P0, ManaColor::White))
        .collect();
    let mut runner = s.build();
    attach_to_player(runner.state_mut(), aura, P0);
    runner.act(GameAction::PassPriority).expect("P0 passa");
    runner.act(GameAction::PassPriority).expect("P1 passa");
    drive_preferring(&mut runner, aura);
    let attacked = runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .is_ok()
        && runner
            .state()
            .combat
            .as_ref()
            .is_some_and(|c| c.attackers.iter().any(|a| a.object_id == bear));
    let tapped = plains
        .iter()
        .filter(|id| runner.state().objects[id].tapped)
        .count();
    (attacked, tapped)
}

/// CR 118.1 + CR 608.2c: com três artefatos o custo é {3}; com três terrenos
/// P0 paga tudo e o Urso ataca.
#[test]
fn overencumbered_scales_the_payment_by_the_enchanted_players_artifacts() {
    assert_eq!(overencumbered(3), (true, 3));
}

/// Controle: com só dois terrenos P0 não cobre {3}, e nenhuma criatura ataca.
#[test]
fn overencumbered_short_of_mana_forbids_attacks() {
    assert!(!overencumbered(2).0);
}

// ---------------------------------------------------------------------------
// Sharae of Numbing Depths — "When Sharae enters, tap target creature an
// opponent controls and put a stun counter on it. Whenever you tap one or more
// untapped creatures your opponents control, draw a card. This ability
// triggers only once each turn."
// ---------------------------------------------------------------------------

const SHARAE: &str = "When Sharae enters, tap target creature an opponent controls and put a stun counter on it. (If a permanent with a stun counter would become untapped, remove one from it instead.)\nWhenever you tap one or more untapped creatures your opponents control, draw a card. This ability triggers only once each turn.";

/// CR 701.26a + CR 603.2c: a entrada de Sharae vira a criatura de P1 (com um
/// marcador de atordoamento), e virar a criatura do oponente compra um card.
#[test]
fn sharae_entering_taps_an_opponents_creature_and_draws() {
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    let sharae = s
        .add_creature_to_hand_from_oracle(P0, "Sharae of Numbing Depths", 3, 3, SHARAE)
        .with_mana_cost(free())
        .id();
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, sharae), "conjura Sharae");
    let before = hand_size(&runner, P0);
    drive_preferring(&mut runner, bear);
    let object = &runner.state().objects[&bear];
    assert!(object.tapped, "a criatura de P1 fica virada");
    assert_eq!(object.counters.get(&CounterType::Stun).copied(), Some(1));
    assert_eq!(
        hand_size(&runner, P0),
        before + 1,
        "virar a criatura do oponente compra"
    );
}

/// Controle: virar uma criatura própria não é virar uma criatura de oponente.
#[test]
fn sharae_ignores_tapping_your_own_creature() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.add_creature_from_oracle(P0, "Sharae of Numbing Depths", 3, 3, SHARAE);
    let own = s.add_creature(P0, "Urso", 2, 2).id();
    let tap = s
        .add_spell_to_hand_from_oracle(P0, "Virar", true, "Tap target creature.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let before = runner.state().players[0].library.len();
    assert!(try_cast(&mut runner, tap), "conjura o virar");
    drive_preferring(&mut runner, own);
    assert!(
        runner.state().objects[&own].tapped,
        "a criatura própria fica virada"
    );
    assert_eq!(
        runner.state().players[0].library.len(),
        before,
        "nenhuma compra"
    );
}

// ---------------------------------------------------------------------------
// Say Its Name — "Exile this card and two other cards named Say Its Name from
// your graveyard: Search your graveyard, hand, and/or library for a card named
// Altanak, the Thrice-Called and put it onto the battlefield."
// ---------------------------------------------------------------------------

const SAY_ITS_NAME: &str = "Mill three cards. Then you may return a creature or land card from your graveyard to your hand.\nExile this card and two other cards named Say Its Name from your graveyard: Search your graveyard, hand, and/or library for a card named Altanak, the Thrice-Called and put it onto the battlefield. If you search your library this way, shuffle. Activate only as a sorcery.";

/// CR 701.17a: a mágica mói três e devolve uma criatura moída para a mão.
#[test]
fn say_its_name_mills_three_and_returns_a_creature() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["L1", "L2", "L3"]);
    let bear = s.add_creature_to_library_top(P0, "Urso", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Say Its Name", false, SAY_ITS_NAME)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Say Its Name");
    drive_preferring(&mut runner, bear);
    assert_eq!(runner.state().objects[&bear].zone, Zone::Hand);
    assert_eq!(
        runner.state().players[0].graveyard.len(),
        3,
        "dois moídos + a mágica"
    );
}

/// P0 tem `copies` cópias de Say Its Name no cemitério e Altanak no grimório.
/// Devolve (a ativação estava disponível, zona de Altanak, cópias no exílio).
fn say_its_name_reunion(copies: usize) -> (bool, Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["L1", "L2"]);
    let altanak = s
        .add_creature_to_library_top(P0, "Altanak, the Thrice-Called", 9, 9)
        .id();
    let first = s
        .add_spell_to_graveyard(P0, "Say Its Name", false)
        .from_oracle_text(SAY_ITS_NAME)
        .id();
    let mut all = vec![first];
    for _ in 1..copies {
        all.push(s.add_spell_to_graveyard(P0, "Say Its Name", false).id());
    }
    let mut runner = s.build();
    let activation = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(
            |a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == first),
        );
    let Some(activation) = activation else {
        return (false, runner.state().objects[&altanak].zone, 0);
    };
    runner.act(activation).expect("ativa do cemitério");
    drive_preferring(&mut runner, altanak);
    let exiled = all
        .iter()
        .filter(|id| runner.state().objects[id].zone == Zone::Exile)
        .count();
    (true, runner.state().objects[&altanak].zone, exiled)
}

/// CR 601.2b + CR 400.1: com três cópias no cemitério, exilar as três busca
/// Altanak e o põe no campo.
#[test]
fn say_its_name_three_copies_bring_altanak() {
    assert_eq!(say_its_name_reunion(3), (true, Zone::Battlefield, 3));
}

/// Controle: com só duas cópias o custo não pode ser pago.
#[test]
fn say_its_name_two_copies_cannot_pay() {
    assert_eq!(say_its_name_reunion(2), (false, Zone::Library, 0));
}

// ---------------------------------------------------------------------------
// Breakthrough — "Draw four cards, then choose X cards in your hand and discard
// the rest."
// ---------------------------------------------------------------------------

const BREAKTHROUGH: &str =
    "Draw four cards, then choose X cards in your hand and discard the rest.";

/// P0 tem 2 cartas na mão além da mágica e 5 no grimório e conjura com X.
/// Devolve (mão de P0, cartas no cemitério de P0 sem contar a mágica).
fn breakthrough(x: u32) -> (usize, usize) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_cards_in_hand(P0, &["M1", "M2"]);
    s.with_library_top(P0, &["L1", "L2", "L3", "L4", "L5"]);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Breakthrough", false, BREAKTHROUGH)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &vec![ManaType::Colorless; x as usize]);
    assert!(try_cast(&mut runner, spell), "conjura Breakthrough");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    (
        hand_size(&runner, P0),
        runner.state().players[0].graveyard.len() - 1,
    )
}

/// CR 701.9a + CR 107.1b: com X = 2, das seis cartas na mão (duas + quatro
/// compradas) P0 fica com duas e descarta as outras quatro.
#[test]
fn breakthrough_keeps_x_cards_and_discards_the_rest() {
    assert_eq!(breakthrough(2), (2, 4));
}

/// Controle: com X = 0 a mão inteira vai para o cemitério; com X maior que a
/// mão nada é descartado (CR 107.1b: a quantidade não fica negativa).
#[test]
fn breakthrough_x_zero_discards_all_and_large_x_discards_nothing() {
    assert_eq!(breakthrough(0), (0, 6));
    assert_eq!(breakthrough(7), (6, 0));
}

// ---------------------------------------------------------------------------
// Creeping Renaissance — "Choose a permanent type. Return all cards of the
// chosen type from your graveyard to your hand. Flashback {5}{G}{G}"
// ---------------------------------------------------------------------------

const CREEPING_RENAISSANCE: &str = "Choose a permanent type. Return all cards of the chosen type from your graveyard to your hand.\nFlashback {5}{G}{G} (You may cast this card from your graveyard for its flashback cost. Then exile it.)";

/// Cemitério de P0: uma criatura, um terreno e um instantâneo. P0 conjura e
/// escolhe `choice`. Devolve (criatura na mão, terreno na mão, instantâneo na
/// mão, opções oferecidas).
fn creeping_renaissance(choice: &str) -> (bool, bool, bool, Vec<String>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature_to_graveyard(P0, "Urso", 2, 2).id();
    let land = s.add_land_to_graveyard(P0, "Pântano").id();
    let bolt = s.add_spell_to_graveyard(P0, "Raio", true).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Creeping Renaissance", false, CREEPING_RENAISSANCE)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Creeping Renaissance");
    let mut offered = Vec::new();
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::NamedChoice { options, .. } => {
                offered = options.clone();
                GameAction::ChooseOption {
                    choice: choice.to_string(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let in_hand = |id: ObjectId| runner.state().objects[&id].zone == Zone::Hand;
    (in_hand(bear), in_hand(land), in_hand(bolt), offered)
}

/// CR 110.4 + CR 205.2a: escolhendo criatura, só a criatura volta para a mão,
/// e a escolha oferece os seis tipos de permanente.
#[test]
fn creeping_renaissance_returns_only_the_chosen_permanent_type() {
    let (bear, land, bolt, offered) = creeping_renaissance("Creature");
    assert_eq!((bear, land, bolt), (true, false, false));
    assert_eq!(offered.len(), 6, "{offered:?}");
    assert!(!offered.iter().any(|o| o == "Instant"), "{offered:?}");
}

/// Controle: escolhendo terreno, volta o terreno e a criatura fica.
#[test]
fn creeping_renaissance_land_choice_leaves_the_creature() {
    let (bear, land, bolt, _) = creeping_renaissance("Land");
    assert_eq!((bear, land, bolt), (false, true, false));
}

// ---------------------------------------------------------------------------
// Sigurd, Jarl of Ravensthorpe — "Boast — {1}: Put a lore counter on target Saga
// you control or remove one from it."
// ---------------------------------------------------------------------------

const SIGURD: &str = "Vigilance, trample, lifelink\nBoast — {1}: Put a lore counter on target Saga you control or remove one from it. (Activate only if this creature attacked this turn and only once each turn.)\nWhenever you put a lore counter on a Saga you control, put a +1/+1 counter on up to one other target creature.";

const LIFE_SAGA: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — You gain 1 life.\nII — You gain 2 life.\nIII — You gain 3 life.";

/// Sigurd atacou neste turno e a Saga de P0 tem um marcador de saber. P0 ativa
/// o Boast mirando a Saga e escolhe o ramo `branch` (0 = pôr, 1 = tirar).
/// Devolve (a ativação estava disponível, marcadores de saber, vida ganha).
fn sigurd_boast(attacked: bool, branch: usize) -> (bool, u32, i32) {
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    let sigurd = s
        .add_creature_from_oracle(P0, "Sigurd, Jarl of Ravensthorpe", 3, 3, SIGURD)
        .id();
    let saga = s
        .add_creature(P0, "Saga da Vida", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(LIFE_SAGA)
        .id();
    s.with_counter(saga, CounterType::Lore, 1);
    let mut runner = s.build();
    if attacked {
        runner
            .state_mut()
            .creatures_attacked_this_turn
            .insert(sigurd);
    }
    give_mana(&mut runner, 0, &[ManaType::Colorless]);
    let start = life(&runner, P0);
    let lore = |runner: &GameRunner| {
        runner.state().objects[&saga]
            .counters
            .get(&CounterType::Lore)
            .copied()
            .unwrap_or(0)
    };
    let Some(activation) = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(
            |a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == sigurd),
        )
    else {
        return (false, lore(&runner), 0);
    };
    runner.act(activation).expect("ativa o Boast");
    let needle = format!("{saga:?}");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ChooseOneOfBranch { .. } => GameAction::ChooseBranch { index: branch },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&needle))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    (true, lore(&runner), life(&runner, P0) - start)
}

/// CR 122.1 + CR 714.2b: pôr um marcador de saber leva a Saga ao capítulo II,
/// que dispara e dá 2 de vida.
#[test]
fn sigurd_boast_adds_a_lore_counter_and_the_chapter_triggers() {
    assert_eq!(sigurd_boast(true, 0), (true, 2, 2));
}

/// CR 608.2d: o outro ramo tira o marcador; nenhum capítulo dispara.
#[test]
fn sigurd_boast_can_remove_the_lore_counter_instead() {
    assert_eq!(sigurd_boast(true, 1), (true, 0, 0));
}

/// Controle: sem ter atacado no turno, o Boast não pode ser ativado.
#[test]
fn sigurd_boast_needs_an_attack_this_turn() {
    assert_eq!(sigurd_boast(false, 0), (false, 1, 0));
}

// ---------------------------------------------------------------------------
// Heartseeker / Blinding Powder — the granted ability's "Unattach <Equipment>"
// cost unattaches the granting Equipment from the creature.
// ---------------------------------------------------------------------------

const HEARTSEEKER: &str = "Equipped creature gets +2/+1 and has \"{T}, Unattach Heartseeker: Destroy target creature.\"\nEquip {5} ({5}: Attach to target creature you control. Equip only as a sorcery.)";
const BLINDING_POWDER: &str = "Equipped creature has \"Unattach Blinding Powder: Prevent all combat damage that would be dealt to this creature this turn.\"\nEquip {2} ({2}: Attach to target creature you control. Equip only as a sorcery.)";
const PLAIN_EQUIPMENT: &str = "Equipped creature gets +1/+0.\nEquip {1}";

/// P0 equipa Heartseeker (Equip {5}) no Portador, que também leva um segundo
/// Equipamento, e ativa a habilidade concedida mirando a Vítima de P1.
/// Devolve (Vítima no campo, Heartseeker ainda anexado, segundo Equipamento
/// ainda anexado, Heartseeker no campo, Portador virado).
fn heartseeker_unattach() -> (bool, bool, bool, bool, bool) {
    use engine::game::effects::attach::attach_to;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bearer = s.add_creature(P0, "Portador", 2, 2).id();
    let victim = s.add_creature(P1, "Vítima", 4, 4).id();
    let hs = s
        .add_artifact_from_oracle(P0, "Heartseeker", HEARTSEEKER)
        .with_subtypes(vec!["Equipment"])
        .id();
    let other = s
        .add_artifact_from_oracle(P0, "Lâmina", PLAIN_EQUIPMENT)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = s.build();
    attach_to(runner.state_mut(), other, bearer);
    give_mana(
        &mut runner,
        0,
        &[
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    equip(&mut runner, hs, bearer);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let index = runner.state().objects[&bearer].abilities.len() - 1;
    runner
        .act(GameAction::ActivateAbility {
            source_id: bearer,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa a habilidade concedida");
    drive_preferring(&mut runner, victim);
    let st = runner.state();
    let attached =
        |id: ObjectId| st.objects[&id].attached_to.and_then(|t| t.as_object()) == Some(bearer);
    (
        st.objects[&victim].zone == Zone::Battlefield,
        attached(hs),
        attached(other),
        st.objects[&hs].zone == Zone::Battlefield,
        st.objects[&bearer].tapped,
    )
}

/// CR 701.3d + CR 201.5a: o custo desanexa o próprio Heartseeker (que fica no
/// campo), não o outro Equipamento, e a criatura-alvo é destruída.
#[test]
fn heartseeker_unattaches_itself_to_destroy_a_creature() {
    assert_eq!(heartseeker_unattach(), (false, false, true, true, true));
}

/// Controle: sem Heartseeker anexado, o Portador não tem habilidade ativada.
#[test]
fn heartseeker_unequipped_grants_nothing() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bearer = s.add_creature(P0, "Portador", 2, 2).id();
    s.add_artifact_from_oracle(P0, "Heartseeker", HEARTSEEKER)
        .with_subtypes(vec!["Equipment"]);
    let mut runner = s.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(runner.state().objects[&bearer].abilities.is_empty());
}

/// O Portador (2/2, Blinding Powder equipado) ataca e a Muralha 3/3 de P1
/// bloqueia; se `activate`, P0 ativa a habilidade concedida após os bloqueios.
/// Devolve (Portador no campo, dano no Portador, Powder ainda anexado, Powder
/// no campo, dano na Muralha).
fn blinding_powder(activate: bool) -> (bool, u32, bool, bool, u32) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bearer = s.add_creature(P0, "Portador", 2, 2).id();
    let wall = s.add_creature(P1, "Muralha", 3, 3).id();
    let powder = s
        .add_artifact_from_oracle(P0, "Blinding Powder", BLINDING_POWDER)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = s.build();
    {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&bearer).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    equip(&mut runner, powder, bearer);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bearer, AttackTarget::Player(P1))])
        .expect("Portador ataca");
    for _ in 0..10 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    runner
        .declare_blockers(&[(wall, bearer)])
        .expect("Muralha bloqueia");
    if activate {
        engine::game::layers::evaluate_layers(runner.state_mut());
        let index = runner.state().objects[&bearer].abilities.len() - 1;
        runner
            .act(GameAction::ActivateAbility {
                source_id: bearer,
                ability_index: index,
                payment_mode: Default::default(),
            })
            .expect("ativa a habilidade concedida");
        drive_preferring(&mut runner, powder);
    }
    runner.combat_damage();
    let st = runner.state();
    (
        st.objects[&bearer].zone == Zone::Battlefield,
        st.objects[&bearer].damage_marked,
        st.objects[&powder].attached_to.and_then(|t| t.as_object()) == Some(bearer),
        st.objects[&powder].zone == Zone::Battlefield,
        st.objects[&wall].damage_marked,
    )
}

/// CR 701.3d + CR 615.1: desanexar o Powder previne todo o dano de combate ao
/// Portador neste turno; o Portador ainda causa o seu dano.
#[test]
fn blinding_powder_unattaches_to_prevent_combat_damage() {
    assert_eq!(blinding_powder(true), (true, 0, false, true, 2));
}

/// Controle: sem ativar, o Portador recebe 3 de dano e morre.
#[test]
fn blinding_powder_unused_leaves_the_bearer_to_die() {
    let (alive, _, attached, on_field, wall_damage) = blinding_powder(false);
    assert_eq!(
        (alive, attached, on_field, wall_damage),
        (false, false, true, 2)
    );
}

// ---------------------------------------------------------------------------
// Mark of Eviction — At the beginning of your upkeep, return enchanted creature
// and all Auras attached to that creature to their owners' hands.
// ---------------------------------------------------------------------------

const MARK_OF_EVICTION: &str = "Enchant creature\nAt the beginning of your upkeep, return enchanted creature and all Auras attached to that creature to their owners' hands.";
const PLAIN_AURA: &str = "Enchant creature\nEnchanted creature gets +1/+1.";

/// Mark of Eviction (de P0) e a Aura "Bênção" (de P1) estão no Alvo de P1; a
/// Aura "Manto" (de P1) está na Testemunha de P1. Passa à manutenção de P0.
/// Devolve as zonas de (Alvo, Mark, Bênção, Testemunha, Manto) e se a mão de P0
/// recebeu a Mark.
fn mark_of_eviction() -> ([Zone; 5], bool) {
    use engine::game::effects::attach::attach_to;
    let mut s = GameScenario::new();
    s.at_phase(Phase::Untap);
    s.with_library_top(P0, &["A1", "A2"]);
    s.with_library_top(P1, &["B1", "B2"]);
    let target = s.add_creature(P1, "Alvo", 2, 2).id();
    let witness = s.add_creature(P1, "Testemunha", 2, 2).id();
    let mark = s
        .add_enchantment_from_oracle(P0, "Mark of Eviction", MARK_OF_EVICTION)
        .with_subtypes(vec!["Aura"])
        .id();
    let blessing = s
        .add_enchantment_from_oracle(P1, "Bênção", PLAIN_AURA)
        .with_subtypes(vec!["Aura"])
        .id();
    let cloak = s
        .add_enchantment_from_oracle(P1, "Manto", PLAIN_AURA)
        .with_subtypes(vec!["Aura"])
        .id();
    let mut runner = s.build();
    attach_to(runner.state_mut(), mark, target);
    attach_to(runner.state_mut(), blessing, target);
    attach_to(runner.state_mut(), cloak, witness);
    runner.pass_both_players();
    resolve_stack(&mut runner);
    let st = runner.state();
    let zone = |id: ObjectId| st.objects[&id].zone;
    (
        [
            zone(target),
            zone(mark),
            zone(blessing),
            zone(witness),
            zone(cloak),
        ],
        st.players[0].hand.contains(&mark),
    )
}

/// CR 303.4 + CR 608.2c: a criatura encantada e todas as Auras nela (inclusive
/// a própria Mark) voltam para a mão dos donos; a outra criatura e a Aura nela
/// ficam.
#[test]
fn mark_of_eviction_returns_the_creature_and_its_auras() {
    let (zones, mark_in_p0_hand) = mark_of_eviction();
    assert_eq!(
        zones,
        [
            Zone::Hand,
            Zone::Hand,
            Zone::Hand,
            Zone::Battlefield,
            Zone::Battlefield
        ]
    );
    assert!(mark_in_p0_hand);
}

// ---------------------------------------------------------------------------
// Ellywick Tumblestrum — [−7]: emblem "Creatures you control have trample and
// haste and get +2/+2 for each differently named dungeon you've completed."
// ---------------------------------------------------------------------------

const ELLYWICK: &str = "[+1]: Venture into the dungeon. (Enter the first room or advance to the next room.)\n[−2]: Look at the top six cards of your library. You may reveal a creature card from among them and put it into your hand. If it's legendary, you gain 3 life. Put the rest on the bottom of your library in a random order.\n[−7]: You get an emblem with \"Creatures you control have trample and haste and get +2/+2 for each differently named dungeon you've completed.\"";

/// P0 completou as masmorras `completed` e ativa o −7 de Ellywick (lealdade 7).
/// Devolve (força, resistência, atropelar, ímpeto) do Guerreiro 2/2 de P0 e a
/// força da Rival 2/2 de P1.
fn ellywick_emblem(completed: &[engine::game::dungeon::DungeonId]) -> (i32, i32, bool, bool, i32) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let warrior = s.add_creature(P0, "Guerreiro", 2, 2).id();
    let rival = s.add_creature(P1, "Rival", 2, 2).id();
    let elly = s
        .add_planeswalker_from_oracle(P0, "Ellywick Tumblestrum", "Ellywick", 7, ELLYWICK)
        .id();
    let mut runner = s.build();
    runner
        .state_mut()
        .dungeon_progress
        .entry(P0)
        .or_default()
        .completed
        .extend(completed.iter().copied());
    runner
        .act(GameAction::ActivateAbility {
            source_id: elly,
            ability_index: 2,
            payment_mode: Default::default(),
        })
        .expect("ativa o −7");
    resolve_stack(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let st = runner.state();
    let w = &st.objects[&warrior];
    (
        w.power.unwrap_or(0),
        w.toughness.unwrap_or(0),
        w.has_keyword(&Keyword::Trample),
        w.has_keyword(&Keyword::Haste),
        st.objects[&rival].power.unwrap_or(0),
    )
}

/// CR 309.7 + CR 114.4: com duas masmorras diferentes completadas, o emblema dá
/// +4/+4, atropelar e ímpeto às criaturas de P0 (e não às de P1).
#[test]
fn ellywick_emblem_counts_completed_dungeons() {
    use engine::game::dungeon::DungeonId;
    assert_eq!(
        ellywick_emblem(&[
            DungeonId::LostMineOfPhandelver,
            DungeonId::TombOfAnnihilation
        ]),
        (6, 6, true, true, 2)
    );
}

/// Controle: sem masmorra completada, só atropelar e ímpeto.
#[test]
fn ellywick_emblem_without_dungeons_gives_only_keywords() {
    assert_eq!(ellywick_emblem(&[]), (2, 2, true, true, 2));
}

// ---------------------------------------------------------------------------
// Guinan, Ancient Advisor — {1}, {T}: Put a +1/+1 counter on each creature you
// control that entered this turn. If you put two or more +1/+1 counters on
// creatures this way, draw a card.
// ---------------------------------------------------------------------------

const GUINAN: &str = "{1}, {T}: Put a +1/+1 counter on each creature you control that entered this turn. If you put two or more +1/+1 counters on creatures this way, draw a card.";

/// P0 controla Guinan (em campo desde o turno anterior), `fresh` criaturas que
/// entraram neste turno e uma Veterana antiga; ativa a habilidade. Devolve
/// (cartas compradas, marcadores na primeira recém-chegada, marcadores na
/// Veterana).
fn guinan(fresh: usize) -> (isize, u32, u32) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    let guinan = s
        .add_creature_from_oracle(P0, "Guinan, Ancient Advisor", 1, 3, GUINAN)
        .id();
    let veteran = s.add_creature(P0, "Veterana", 2, 2).id();
    let newcomers: Vec<ObjectId> = (0..fresh)
        .map(|i| s.add_creature(P0, &format!("Recém-chegada {i}"), 1, 1).id())
        .collect();
    let mut runner = s.build();
    let turn = runner.state().turn_number;
    for id in [guinan, veteran] {
        let obj = runner.state_mut().objects.get_mut(&id).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    for id in &newcomers {
        runner
            .state_mut()
            .objects
            .get_mut(id)
            .unwrap()
            .entered_battlefield_turn = Some(turn);
    }
    give_mana(&mut runner, 0, &[ManaType::Colorless]);
    let before = hand_size(&runner, P0) as isize;
    runner
        .act(GameAction::ActivateAbility {
            source_id: guinan,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa Guinan");
    resolve_stack(&mut runner);
    let st = runner.state();
    let p1p1 = |id: ObjectId| {
        st.objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (
        hand_size(&runner, P0) as isize - before,
        newcomers.first().map_or(0, |id| p1p1(*id)),
        p1p1(veteran),
    )
}

/// CR 122.1 + CR 608.2c: dois marcadores colocados nas duas recém-chegadas
/// (a Veterana fica sem) e P0 compra uma carta.
#[test]
fn guinan_draws_after_two_counters() {
    assert_eq!(guinan(2), (1, 1, 0));
}

/// Controle: só um marcador colocado, sem compra.
#[test]
fn guinan_does_not_draw_after_one_counter() {
    assert_eq!(guinan(1), (0, 1, 0));
}

// ---------------------------------------------------------------------------
// Predatory Focus — "You may have creatures you control assign their combat
// damage this turn as though they weren't blocked."
// ---------------------------------------------------------------------------

const PREDATORY_FOCUS: &str = "You may have creatures you control assign their combat damage this turn as though they weren't blocked.";

/// P0 (depois de resolver Predatory Focus, se `cast`) ataca com um Urso 3/3 que
/// uma Parede 0/4 de P1 bloqueia; na atribuição de dano, P0 escolhe "como se não
/// estivesse bloqueado" sempre que o motor oferecer. Devolve (o modo foi
/// oferecido, vida de P1, dano marcado na Parede).
fn predatory_focus(cast: bool) -> (bool, i32, u32) {
    use engine::game::combat::AttackTarget;
    use engine::types::game_state::CombatDamageAssignmentMode;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let focus = s
        .add_spell_to_hand_from_oracle(P0, "Predatory Focus", false, PREDATORY_FOCUS)
        .with_mana_cost(free())
        .id();
    let bear = s.add_creature(P0, "Urso", 3, 3).id();
    let wall = s.add_creature(P1, "Parede", 0, 4).id();
    let mut runner = s.build();
    if cast {
        assert!(try_cast(&mut runner, focus), "conjura");
        // "You may have …": P0 aceita na resolução; a escolha por criatura
        // vem depois, na atribuição de dano.
        for _ in 0..40 {
            match runner.state().waiting_for.clone() {
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => {
                    runner.act(GameAction::PassPriority).expect("passa");
                }
                WaitingFor::OptionalEffectChoice { .. } => {
                    runner
                        .act(GameAction::DecideOptionalEffect { accept: true })
                        .expect("aceita");
                }
                other => panic!("espera inesperada: {other:?}"),
            }
        }
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    runner.declare_blockers(&[(wall, bear)]).expect("bloqueia");
    let mut offered = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::AssignCombatDamage {
                total_damage,
                blockers,
                assignment_modes,
                ..
            } => {
                let action =
                    if assignment_modes.contains(&CombatDamageAssignmentMode::AsThoughUnblocked) {
                        offered = true;
                        GameAction::AssignCombatDamage {
                            mode: CombatDamageAssignmentMode::AsThoughUnblocked,
                            assignments: vec![],
                            trample_damage: 0,
                            controller_damage: 0,
                        }
                    } else {
                        GameAction::AssignCombatDamage {
                            mode: CombatDamageAssignmentMode::Normal,
                            assignments: vec![(blockers[0].blocker_id, total_damage)],
                            trample_damage: 0,
                            controller_damage: 0,
                        }
                    };
                runner.act(action).expect("atribui o dano");
            }
            WaitingFor::Priority { .. }
                if matches!(
                    runner.state().phase,
                    Phase::EndCombat | Phase::PostCombatMain | Phase::End
                ) =>
            {
                break
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => break,
        }
    }
    let wall_damage = runner.state().objects[&wall].damage_marked;
    (offered, life(&runner, P1), wall_damage)
}

/// CR 510.1c + CR 609.4: com Predatory Focus resolvida, o Urso bloqueado pode
/// atribuir os 3 de dano a P1 como se não estivesse bloqueado.
#[test]
fn predatory_focus_lets_a_blocked_creature_hit_the_player() {
    assert_eq!(predatory_focus(true), (true, 17, 0));
}

/// Controle: sem a mágica, o Urso bloqueado só pode causar dano à Parede.
#[test]
fn predatory_focus_absent_keeps_the_damage_on_the_blocker() {
    assert_eq!(predatory_focus(false), (false, 20, 3));
}

// ---------------------------------------------------------------------------
// Ward of Piety — "Enchant creature / {1}{W}: The next 1 damage that would be
// dealt to enchanted creature this turn is dealt to any target instead."
// ---------------------------------------------------------------------------

const WARD_OF_PIETY: &str = "Enchant creature\n{1}{W}: The next 1 damage that would be dealt to enchanted creature this turn is dealt to any target instead.";

/// O Urso 3/3 de P0 (encantado pela Ward of Piety) ataca e o Bloqueador 2/2 de
/// P1 o bloqueia. Se `activate`, depois dos bloqueios P0 ativa a Ward
/// escolhendo o Alvo 1/4 de P1. Devolve (dano no Urso, dano no Alvo).
fn ward_of_piety(activate: bool) -> (u32, u32) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let ward = s
        .add_enchantment_from_oracle(P0, "Ward of Piety", WARD_OF_PIETY)
        .with_subtypes(vec!["Aura"])
        .id();
    let bear = s.add_creature(P0, "Urso", 3, 3).id();
    let blocker = s.add_creature(P1, "Bloqueador", 2, 2).id();
    let victim = s.add_creature(P1, "Alvo", 1, 4).id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), ward, bear);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    runner
        .declare_blockers(&[(blocker, bear)])
        .expect("bloqueia");
    if activate {
        give_mana(&mut runner, 0, &[ManaType::Colorless, ManaType::White]);
        runner
            .act(GameAction::ActivateAbility {
                source_id: ward,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("ativa a Ward");
        drive_preferring(&mut runner, victim);
    }
    runner.combat_damage();
    let st = runner.state();
    (
        st.objects[&bear].damage_marked,
        st.objects[&victim].damage_marked,
    )
}

/// CR 614.9 + CR 303.4m: 1 dos 2 de dano do Bloqueador no Urso encantado vai
/// para o Alvo escolhido.
#[test]
fn ward_of_piety_redirects_one_damage_from_the_enchanted_creature() {
    assert_eq!(ward_of_piety(true), (1, 1));
}

/// Controle: sem ativar, o Urso leva os 2 de dano e o Alvo nada.
#[test]
fn ward_of_piety_unactivated_redirects_nothing() {
    assert_eq!(ward_of_piety(false), (2, 0));
}

// ---------------------------------------------------------------------------
// Pirated Copy — You may have this creature enter as a copy of any creature on
// the battlefield, except it's a Pirate in addition to its other types and it
// has "Whenever this creature or another creature with the same name deals
// combat damage to a player, you draw a card."
// ---------------------------------------------------------------------------

const PIRATED_COPY: &str = "You may have this creature enter as a copy of any creature on the battlefield, except it's a Pirate in addition to its other types and it has \"Whenever this creature or another creature with the same name deals combat damage to a player, you draw a card.\"";

/// P0 tem "Urso" e "Lobo" no campo e conjura Pirated Copy copiando `copied`;
/// depois só o Urso ataca P1. Devolve (nome da cópia, cartas compradas).
fn pirated_copy(copy_the_bear: bool) -> (String, usize) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["C1", "C2", "C3"]);
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let wolf = s.add_creature(P0, "Lobo", 3, 3).id();
    let copy = s
        .add_creature_to_hand_from_oracle(P0, "Pirated Copy", 0, 0, PIRATED_COPY)
        .with_subtypes(vec!["Shapeshifter", "Pirate"])
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let copied = if copy_the_bear { bear } else { wolf };
    assert!(try_cast(&mut runner, copy), "conjura Pirated Copy");
    drive_preferring(&mut runner, copied);
    let name = runner.state().objects[&copy].name.clone();
    let before = hand_size(&runner, P0);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("Urso ataca");
    runner.combat_damage();
    resolve_stack(&mut runner);
    (name, hand_size(&runner, P0) - before)
}

/// CR 707.9a + CR 201.2a: a cópia do Urso ganha o gatilho; o Urso original é
/// "outra criatura com o mesmo nome" e, ao causar dano de combate, P0 compra.
#[test]
fn pirated_copy_draws_when_a_creature_with_its_name_deals_combat_damage() {
    assert_eq!(pirated_copy(true), ("Urso".to_string(), 1));
}

/// Controle: copiando o Lobo, o Urso que ataca não tem o mesmo nome.
#[test]
fn pirated_copy_ignores_creatures_with_another_name() {
    assert_eq!(pirated_copy(false), ("Lobo".to_string(), 0));
}

// ---------------------------------------------------------------------------
// Bronze Bombshell — When a player other than this creature's owner controls
// it, that player sacrifices it. If the player does, this creature deals 7
// damage to the player.
// ---------------------------------------------------------------------------

const BRONZE_BOMBSHELL: &str = "When a player other than this creature's owner controls it, that player sacrifices it. If the player does, this creature deals 7 damage to the player.";

/// A Bombshell é de P1; se `steal`, P0 conjura "Roubo" (ganhar o controle da
/// criatura-alvo). Devolve (zona da Bombshell, dono do cemitério, vida de P0,
/// vida de P1).
fn bronze_bombshell(steal: bool) -> (Zone, bool, i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bomb = s
        .add_creature_from_oracle(P1, "Bronze Bombshell", 4, 1, BRONZE_BOMBSHELL)
        .as_artifact_creature()
        .id();
    let theft = s
        .add_spell_to_hand_from_oracle(P0, "Roubo", false, "Gain control of target creature.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if steal {
        assert!(try_cast(&mut runner, theft), "conjura Roubo");
        drive_preferring(&mut runner, bomb);
    }
    resolve_stack(&mut runner);
    let st = runner.state();
    (
        st.objects[&bomb].zone,
        st.players[1].graveyard.contains(&bomb),
        life(&runner, P0),
        life(&runner, P1),
    )
}

/// CR 603.8 + CR 108.3: quando P0 passa a controlar a Bombshell de P1, P0 a
/// sacrifica (ela vai ao cemitério do dono) e leva 7 de dano.
#[test]
fn bronze_bombshell_explodes_on_the_thief() {
    assert_eq!(bronze_bombshell(true), (Zone::Graveyard, true, 13, 20));
}

/// Controle: controlada pelo dono, nada acontece.
#[test]
fn bronze_bombshell_stays_put_with_its_owner() {
    assert_eq!(bronze_bombshell(false), (Zone::Battlefield, false, 20, 20));
}

// ---------------------------------------------------------------------------
// Dancing Sword — When equipped creature dies, you may have this Equipment
// become a 2/1 Construct artifact creature with flying and ward {1}. If you
// do, it isn't an Equipment.
// ---------------------------------------------------------------------------

const DANCING_SWORD: &str = "Equipped creature gets +2/+1.\nWhen equipped creature dies, you may have this Equipment become a 2/1 Construct artifact creature with flying and ward {1}. If you do, it isn't an Equipment.\nEquip {1}";

/// Responde aos "you may" com `accept`; nos demais prompts, a primeira ação.
fn drive_answering(runner: &mut GameRunner, accept: bool) {
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("decide");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
}

/// A Espada está no Portador de P0; P0 conjura "Fim" (destruir a criatura-alvo)
/// no Portador e responde `accept` ao gatilho. Devolve (é criatura, é
/// Equipamento, é Construto, voa, poder/resistência).
fn dancing_sword(accept: bool) -> (bool, bool, bool, bool, (i32, i32)) {
    use engine::game::effects::attach::attach_to;
    use engine::types::card_type::CoreType;
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bearer = s.add_creature(P0, "Portador", 2, 2).id();
    let sword = s
        .add_artifact_from_oracle(P0, "Dancing Sword", DANCING_SWORD)
        .with_subtypes(vec!["Equipment"])
        .id();
    let kill = s
        .add_spell_to_hand_from_oracle(P0, "Fim", false, "Destroy target creature.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    attach_to(runner.state_mut(), sword, bearer);
    assert!(try_cast(&mut runner, kill), "conjura Fim");
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => break,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{bearer:?}")))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("alvo");
                runner.act(pick).expect("escolhe");
            }
        }
    }
    drive_answering(&mut runner, accept);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let st = runner.state();
    let obj = &st.objects[&sword];
    assert_eq!(st.objects[&bearer].zone, Zone::Graveyard);
    (
        obj.card_types.core_types.contains(&CoreType::Creature),
        obj.card_types.subtypes.iter().any(|t| t == "Equipment"),
        obj.card_types.subtypes.iter().any(|t| t == "Construct"),
        obj.has_keyword(&Keyword::Flying),
        (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0)),
    )
}

/// CR 205.3g + CR 613.1d: aceitando, a Espada vira um Construto 2/1 voador e
/// deixa de ser Equipamento.
#[test]
fn dancing_sword_becomes_a_flying_construct_that_isnt_an_equipment() {
    assert_eq!(dancing_sword(true), (true, false, true, true, (2, 1)));
}

/// Controle: recusando, a Espada continua um Equipamento sem ser criatura.
#[test]
fn dancing_sword_declined_stays_an_equipment() {
    let (creature, equipment, construct, _, _) = dancing_sword(false);
    assert_eq!((creature, equipment, construct), (false, true, false));
}

// ---------------------------------------------------------------------------
// Prairie Dog — {4}{W}: Until end of turn, if you would put one or more +1/+1
// counters on a creature you control, put that many plus one +1/+1 counters on
// it instead.
// ---------------------------------------------------------------------------

const PRAIRIE_DOG: &str = "Lifelink\nAt the beginning of your end step, if you haven't cast a spell from your hand this turn, put a +1/+1 counter on this creature.\n{4}{W}: Until end of turn, if you would put one or more +1/+1 counters on a creature you control, put that many plus one +1/+1 counters on it instead.";

/// P0 tem Prairie Dog e o Urso; se `activate`, ativa a habilidade. Depois
/// conjura "Bênção" (um marcador +1/+1 na criatura-alvo) no `target`. Devolve
/// os marcadores +1/+1 no alvo.
fn prairie_dog(activate: bool, own_target: bool) -> u32 {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let dog = s
        .add_creature_from_oracle(P0, "Prairie Dog", 2, 2, PRAIRIE_DOG)
        .with_subtypes(vec!["Squirrel"])
        .id();
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let foe = s.add_creature(P1, "Rival", 2, 2).id();
    let bless = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Bênção",
            false,
            "Put a +1/+1 counter on target creature.",
        )
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if activate {
        give_mana(
            &mut runner,
            0,
            &[
                ManaType::White,
                ManaType::Colorless,
                ManaType::Colorless,
                ManaType::Colorless,
                ManaType::Colorless,
            ],
        );
        runner
            .act(GameAction::ActivateAbility {
                source_id: dog,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("ativa Prairie Dog");
        resolve_stack(&mut runner);
    }
    let target = if own_target { bear } else { foe };
    assert!(try_cast(&mut runner, bless), "conjura Bênção");
    drive_preferring(&mut runner, target);
    runner.state().objects[&target]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 614.1a + CR 122.6: depois de ativar, um marcador +1/+1 posto numa
/// criatura de P0 vira dois.
#[test]
fn prairie_dog_adds_one_more_plus_one_counter() {
    assert_eq!(prairie_dog(true, true), 2);
}

/// Controle: sem ativar, só um marcador; ativado, a criatura do oponente
/// também recebe só um.
#[test]
fn prairie_dog_needs_activation_and_only_helps_your_creatures() {
    assert_eq!(prairie_dog(false, true), 1);
    assert_eq!(prairie_dog(true, false), 1);
}

// ---------------------------------------------------------------------------
// Meticulous Excavation — {2}{W}: Return target permanent you control to its
// owner's hand. If it has unearth, instead exile it, then return that card to
// its owner's hand. Activate only during your turn.
// ---------------------------------------------------------------------------

const METICULOUS_EXCAVATION: &str = "{2}{W}: Return target permanent you control to its owner's hand. If it has unearth, instead exile it, then return that card to its owner's hand. Activate only during your turn.";

/// P0 ativa a Excavation no "Ressurgido" (com Unearth se `unearth`). Devolve
/// (zona final do nome "Ressurgido", se ele passou pelo exílio).
fn meticulous_excavation(unearth: bool) -> (bool, bool) {
    use engine::types::events::GameEvent;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let excavation = s
        .add_enchantment_from_oracle(P0, "Meticulous Excavation", METICULOUS_EXCAVATION)
        .id();
    let text = if unearth { "Unearth {B}" } else { "" };
    let target = s
        .add_creature_from_oracle(P0, "Ressurgido", 2, 2, text)
        .id();
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[ManaType::White, ManaType::Colorless, ManaType::Colorless],
    );
    let mut events: Vec<GameEvent> = Vec::new();
    let r = runner
        .act(GameAction::ActivateAbility {
            source_id: excavation,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa Excavation");
    events.extend(r.events);
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{target:?}")))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        events.extend(runner.act(action).expect("responde").events);
    }
    let st = runner.state();
    let in_hand = st.players[0]
        .hand
        .iter()
        .any(|id| st.objects[id].name == "Ressurgido");
    let exiled = events.iter().any(|e| {
        matches!(
            e,
            GameEvent::ZoneChanged {
                to: Zone::Exile,
                from: Some(Zone::Battlefield),
                ..
            }
        )
    });
    (in_hand, exiled)
}

/// CR 702.84a + CR 614.6: com unearth, a permanente é exilada e a carta volta
/// à mão do dono.
#[test]
fn meticulous_excavation_exiles_an_unearth_card_then_returns_it() {
    assert_eq!(meticulous_excavation(true), (true, true));
}

/// Controle: sem unearth, só volta para a mão, sem passar pelo exílio.
#[test]
fn meticulous_excavation_bounces_a_permanent_without_unearth() {
    assert_eq!(meticulous_excavation(false), (true, false));
}

// ---------------------------------------------------------------------------
// Dementia Sliver — All Slivers have "{T}: Choose a card name. Target opponent
// reveals a card at random from their hand. If that card has the chosen name,
// that player discards it. Activate only during your turn."
// ---------------------------------------------------------------------------

const DEMENTIA_SLIVER: &str = "All Slivers have \"{T}: Choose a card name. Target opponent reveals a card at random from their hand. If that card has the chosen name, that player discards it. Activate only during your turn.\"";

/// A mão de P1 tem só `card_in_hand`; P0 ativa a habilidade da Dementia Sliver
/// nomeando "Llanowar Elves". Devolve (cartas na mão de P1, no cemitério de P1).
fn dementia_sliver(card_in_hand: &str) -> (usize, usize) {
    use engine::types::ability::ChoiceType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let sliver = s
        .add_creature_from_oracle(P0, "Dementia Sliver", 3, 3, DEMENTIA_SLIVER)
        .with_subtypes(vec!["Sliver"])
        .id();
    s.add_creature_to_hand(P1, card_in_hand, 1, 1);
    let mut runner = s.build();
    // The card-name choice validates against the game's name pool.
    runner.state_mut().all_card_names =
        std::sync::Arc::from(["Llanowar Elves".to_string(), "Grizzly Bears".to_string()]);
    {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&sliver).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let index = runner.state().objects[&sliver].abilities.len() - 1;
    runner
        .act(GameAction::ActivateAbility {
            source_id: sliver,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa a habilidade concedida");
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::NamedChoice {
                choice_type: ChoiceType::CardName { .. },
                ..
            } => GameAction::ChooseOption {
                choice: "Llanowar Elves".to_string(),
            },
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .find(|a| {
                    format!("{a:?}").contains("P1") || format!("{a:?}").contains("PlayerId(1)")
                })
                .or_else(|| {
                    engine::ai_support::legal_actions(runner.state())
                        .into_iter()
                        .next()
                })
                .expect("ação"),
        };
        runner.act(action).expect("responde");
    }
    let st = runner.state();
    (st.players[1].hand.len(), st.players[1].graveyard.len())
}

/// CR 201.4 + CR 201.2a + CR 608.2c: a carta revelada tem o nome escolhido e é descartada.
#[test]
fn dementia_sliver_discards_the_revealed_card_with_the_chosen_name() {
    assert_eq!(dementia_sliver("Llanowar Elves"), (0, 1));
}

/// Controle: com outro nome, a carta revelada fica na mão.
#[test]
fn dementia_sliver_keeps_a_card_with_another_name() {
    assert_eq!(dementia_sliver("Grizzly Bears"), (1, 0));
}

// ---------------------------------------------------------------------------
// Zariel, Archduke of Avernus — [−6]: You get an emblem with "At the end of the
// first combat phase on your turn, untap target creature you control. After
// this phase, there is an additional combat phase."
// ---------------------------------------------------------------------------

const ZARIEL: &str = "[+1]: Creatures you control get +1/+0 and gain haste until end of turn.\n[0]: Create a 1/1 red Devil creature token with \"When this token dies, it deals 1 damage to any target.\"\n[−6]: You get an emblem with \"At the end of the first combat phase on your turn, untap target creature you control. After this phase, there is an additional combat phase.\"";

/// Se `ultimate`, P0 ativa o −6 de Zariel; depois o Urso ataca P1. Devolve
/// (houve uma segunda fase de combate, Urso desvirado no início dela).
fn zariel(ultimate: bool) -> (bool, bool) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let zariel = s
        .add_planeswalker_from_oracle(P0, "Zariel, Archduke of Avernus", "Zariel", 7, ZARIEL)
        .id();
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let mut runner = s.build();
    if ultimate {
        runner
            .act(GameAction::ActivateAbility {
                source_id: zariel,
                ability_index: 2,
                payment_mode: Default::default(),
            })
            .expect("ativa o −6");
        resolve_stack(&mut runner);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("Urso ataca");
    let mut saw_end_combat = false;
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::EndCombat {
            saw_end_combat = true;
        }
        if saw_end_combat
            && (st.phase == Phase::BeginCombat
                || matches!(st.waiting_for, WaitingFor::DeclareAttackers { .. }))
        {
            return (true, !st.objects[&bear].tapped);
        }
        if st.phase == Phase::PostCombatMain {
            return (false, !st.objects[&bear].tapped);
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{bear:?}")))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("responde");
    }
    panic!("o combate não terminou");
}

/// CR 114.4 + CR 500.8 + CR 511.2: com o emblema, no fim do primeiro combate o
/// Urso desvira e há uma fase de combate adicional.
#[test]
fn zariel_emblem_untaps_and_adds_a_combat_phase() {
    assert_eq!(zariel(true), (true, true));
}

/// Controle: sem o emblema, o turno segue para a segunda fase principal com o
/// Urso virado.
#[test]
fn zariel_without_the_emblem_has_one_combat() {
    assert_eq!(zariel(false), (false, false));
}

// ---------------------------------------------------------------------------
// Evolving Adaptive — This creature enters with an oil counter on it. This
// creature gets +1/+1 for each oil counter on it. Whenever another creature you
// control enters, if that creature has greater power or toughness than this
// creature, put an oil counter on this creature.
// ---------------------------------------------------------------------------

const EVOLVING_ADAPTIVE: &str = "This creature enters with an oil counter on it.\nThis creature gets +1/+1 for each oil counter on it.\nWhenever another creature you control enters, if that creature has greater power or toughness than this creature, put an oil counter on this creature.";

/// Evolving Adaptive (1/1, sem marcadores) está no campo de P0; P0 conjura uma
/// criatura `power`/`toughness`. Devolve os marcadores de óleo na Adaptive.
fn evolving_adaptive(power: i32, toughness: i32) -> u32 {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let adaptive = s
        .add_creature_from_oracle(P0, "Evolving Adaptive", 1, 1, EVOLVING_ADAPTIVE)
        .with_subtypes(vec!["Phyrexian", "Warrior"])
        .id();
    let newcomer = s
        .add_creature_to_hand_from_oracle(P0, "Recém-chegado", power, toughness, "")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, newcomer), "conjura a criatura");
    resolve_stack(&mut runner);
    runner.state().objects[&adaptive]
        .counters
        .get(&CounterType::Generic("oil".to_string()))
        .copied()
        .unwrap_or(0)
}

/// CR 603.4 + CR 208.1: uma criatura com mais força (ou mais resistência) que
/// a Adaptive dá um marcador de óleo.
#[test]
fn evolving_adaptive_grows_when_a_bigger_creature_enters() {
    assert_eq!(evolving_adaptive(2, 1), 1);
    assert_eq!(evolving_adaptive(1, 3), 1);
}

/// Controle: uma criatura do mesmo tamanho não dá marcador.
#[test]
fn evolving_adaptive_ignores_a_creature_no_bigger() {
    assert_eq!(evolving_adaptive(1, 1), 0);
}

const SHOWSTOPPING_SURPRISE: &str = "Choose target creature you control. Turn it face up if it's face down. Then it deals damage equal to its power to each other creature.";

/// P0 conjura Showstopping Surprise na sua criatura "Estrela" 5/5, manifestada
/// com a face para baixo se `face_down`. P1 tem uma "Plateia" 6/6. Devolve
/// (Estrela ficou com a face para baixo, dano na Estrela, dano na Plateia).
fn showstopping_surprise(face_down: bool) -> (bool, u32, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let star = if face_down {
        s.add_creature_to_library_top(P0, "Estrela", 5, 5).id()
    } else {
        s.add_creature(P0, "Estrela", 5, 5).id()
    };
    let crowd = s.add_creature(P1, "Plateia", 6, 6).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Showstopping Surprise", true, SHOWSTOPPING_SURPRISE)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if face_down {
        let mut events = Vec::new();
        engine::game::morph::manifest(runner.state_mut(), P0, &mut events).expect("manifesta");
        assert!(
            runner.state().objects[&star].face_down,
            "Estrela manifestada"
        );
        assert_eq!(runner.state().objects[&star].power, Some(2));
    }
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![star],
            payment_mode: Default::default(),
        })
        .expect("conjura Showstopping Surprise");
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{star:?}")))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("ação")
            }
        };
        runner.act(action).expect("responde");
    }
    let st = runner.state();
    (
        st.objects[&star].face_down,
        st.objects[&star].damage_marked,
        st.objects[&crowd].damage_marked,
    )
}

/// CR 708.7 + CR 708.8: a criatura com a face para baixo vira 5/5 e causa 5 de
/// dano a cada outra criatura, mas não a si mesma.
#[test]
fn showstopping_surprise_turns_the_creature_face_up_then_it_deals_its_power() {
    assert_eq!(showstopping_surprise(true), (false, 0, 5));
}

/// Controle: já com a face para cima, só causa o dano.
#[test]
fn showstopping_surprise_with_a_face_up_creature_only_deals_damage() {
    assert_eq!(showstopping_surprise(false), (false, 0, 5));
}

const ASSIMILATION_ASSESSOR: &str = "When this creature enters, exile target opponent's graveyard.\nWhenever this creature attacks, assimilate a creature card exiled with it. (Put it onto the battlefield under your control with a +1/+1 counter. It's a Borg artifact creature and loses all other creature types.)";

/// P0 conjura o Assessor (cemitério de P1: um "Morto" 3/3 se `with_creature`,
/// sempre um "Terreno Morto") e depois ataca com ele. Devolve (zona e
/// controlador do Morto, marcadores +1/+1, é artefato, subtipos, tamanho do
/// cemitério de P1 depois do ETB).
fn assimilation_assessor(
    with_creature: bool,
) -> (Option<(Zone, PlayerId)>, u32, bool, Vec<String>, usize) {
    use engine::game::combat::AttackTarget;
    use engine::types::card_type::CoreType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let dead = with_creature.then(|| {
        s.add_creature_to_graveyard(P1, "Morto", 3, 3)
            .with_subtypes(vec!["Zombie"])
            .id()
    });
    s.add_land_to_graveyard(P1, "Terreno Morto");
    let assessor = s
        .add_creature_to_hand_from_oracle(P0, "Assimilation Assessor", 3, 3, ASSIMILATION_ASSESSOR)
        .as_artifact_creature()
        .with_subtypes(vec!["Borg"])
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    // CR 205.3m: "creature types" is resolved against the game's type list.
    runner.state_mut().all_creature_types = vec!["Zombie".to_string(), "Borg".to_string()];
    let card_id = runner.state().objects[&assessor].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: assessor,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("conjura o Assessor");
    resolve_stack(&mut runner);
    let graveyard_after_etb = runner.state().players[1].graveyard.len();
    {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&assessor).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(assessor, AttackTarget::Player(P1))])
        .expect("o Assessor ataca");
    resolve_stack(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let st = runner.state();
    let Some(dead) = dead else {
        let returned = st
            .battlefield
            .iter()
            .filter(|id| st.objects[id].owner == P1)
            .count();
        return (None, returned as u32, false, vec![], graveyard_after_etb);
    };
    let obj = &st.objects[&dead];
    (
        Some((obj.zone, obj.controller)),
        obj.counters
            .get(&engine::types::counter::CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        obj.card_types.core_types.contains(&CoreType::Artifact),
        obj.card_types.subtypes.clone(),
        graveyard_after_etb,
    )
}

/// CR 607.2a + CR 110.2a: a criatura exilada pelo Assessor entra sob o controle de P0
/// com um marcador +1/+1, como criatura artefato Borg sem outros tipos.
#[test]
fn assimilation_assessor_assimilates_a_creature_card_it_exiled() {
    assert_eq!(
        assimilation_assessor(true),
        (
            Some((Zone::Battlefield, P0)),
            1,
            true,
            vec!["Borg".to_string()],
            0
        )
    );
}

/// Controle: só um terreno foi exilado, nada volta.
#[test]
fn assimilation_assessor_returns_nothing_without_an_exiled_creature_card() {
    assert_eq!(assimilation_assessor(false), (None, 0, false, vec![], 0));
}

const PERILOUS_PREDICAMENT: &str =
    "Each opponent sacrifices an artifact creature and a nonartifact creature of their choice.";

/// P0 conjura Perilous Predicament. Os dois jogadores têm um "Autômato"
/// (criatura artefato) e um "Lobo"; P1 tem o Lobo só se `opponent_has_wolf`.
/// Devolve os nomes que sobraram no campo de cada jogador.
fn perilous_predicament(opponent_has_wolf: bool) -> (Vec<String>, Vec<String>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        s.add_creature(player, "Autômato", 2, 2)
            .as_artifact_creature();
        if player == P0 || opponent_has_wolf {
            s.add_creature(player, "Lobo", 2, 2);
        }
    }
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Perilous Predicament", true, PERILOUS_PREDICAMENT)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Perilous Predicament");
    resolve_stack(&mut runner);
    let st = runner.state();
    let names = |player: PlayerId| {
        let mut v: Vec<String> = st
            .battlefield
            .iter()
            .filter(|id| st.objects[id].controller == player)
            .map(|id| st.objects[id].name.clone())
            .collect();
        v.sort();
        v
    };
    (names(P0), names(P1))
}

/// CR 701.21a: o oponente sacrifica a criatura artefato e a não artefato.
#[test]
fn perilous_predicament_opponent_sacrifices_one_of_each() {
    assert_eq!(
        perilous_predicament(true),
        (vec!["Autômato".to_string(), "Lobo".to_string()], vec![])
    );
}

/// Controle: sem criatura não artefato, o oponente sacrifica só o artefato.
#[test]
fn perilous_predicament_with_only_an_artifact_creature() {
    assert_eq!(
        perilous_predicament(false),
        (vec!["Autômato".to_string(), "Lobo".to_string()], vec![])
    );
}

const OURA: &str = "Flash\nFlying, Lifelink\n\
As long as the top card of your library is a Faerie or instant card, you may look at it any time and you may cast it.\n\
You may cast Faerie spells as though they had flash.";

/// P0 controla Oura, the Imitator. O topo do grimório de P0 é uma
/// instantânea ("Bênção": ganhe 3 de vida) se `instant_on_top`, senão uma
/// criatura não Fada ("Urso"). P0 tenta conjurar o card do topo.
/// Devolve (conjurou?, vida de P0, zona do card do topo).
fn oura_the_imitator(instant_on_top: bool) -> (bool, i32, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature(P0, "Oura, the Imitator", 1, 1)
        .with_subtypes(vec!["Faerie", "Noble"])
        .from_oracle_text(OURA);
    let top = if instant_on_top {
        s.add_spell_to_library_top(P0, "Bênção", true)
            .from_oracle_text("You gain 3 life.")
            .with_mana_cost(free())
            .id()
    } else {
        s.add_creature_to_library_top(P0, "Urso", 2, 2)
            .with_subtypes(vec!["Bear"])
            .with_mana_cost(free())
            .id()
    };
    let mut runner = s.build();
    let cast = try_cast(&mut runner, top);
    resolve_stack(&mut runner);
    let st = runner.state();
    (cast, st.players[0].life, st.objects[&top].zone)
}

/// CR 401.5 + CR 601.2a + CR 611.3a: com uma instantânea no topo, P0 pode
/// conjurá-la direto do grimório.
#[test]
fn oura_the_imitator_casts_an_instant_from_the_top_of_the_library() {
    assert_eq!(oura_the_imitator(true), (true, 23, Zone::Graveyard));
}

/// Controle: uma criatura que não é Fada no topo não pode ser conjurada.
#[test]
fn oura_the_imitator_cannot_cast_a_non_faerie_creature_from_the_top() {
    assert_eq!(oura_the_imitator(false), (false, 20, Zone::Library));
}

const CHIEF_MONTGOMERY_SCOTT: &str = "Strange new worlds — {6}, {T}: You may put a creature or Spacecraft card from your hand onto the battlefield. It enters with X additional +1/+1 counters on it if it's a creature and X additional charge counters on it if it's a Spacecraft, where X is the number of differently named lands you control.";

/// P0 controla Chief Montgomery Scott, três terrenos com os nomes `lands` e
/// um "Urso" 2/2 na mão. Ativa a habilidade e põe o Urso no campo.
/// Devolve (zona do Urso, marcadores +1/+1 nele).
fn chief_montgomery_scott(lands: [&str; 3]) -> (Zone, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let scott = s
        .add_creature_from_oracle(P0, "Chief Montgomery Scott", 3, 3, CHIEF_MONTGOMERY_SCOTT)
        .id();
    for land in lands {
        s.add_land(P0, land);
    }
    let bear = s.add_creature_to_hand(P0, "Urso", 2, 2).id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Colorless; 6]);
    runner
        .act(GameAction::ActivateAbility {
            source_id: scott,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa a habilidade");
    drive_preferring(&mut runner, bear);
    let obj = &runner.state().objects[&bear];
    let counters = obj
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (obj.zone, counters)
}

/// CR 122.6 + CR 614.1c: a criatura entra com um marcador +1/+1 por terreno
/// de nome diferente (Floresta, Ilha, Pântano = 3).
#[test]
fn chief_montgomery_scott_counts_differently_named_lands() {
    assert_eq!(
        chief_montgomery_scott(["Floresta", "Ilha", "Pântano"]),
        (Zone::Battlefield, 3)
    );
}

/// Controle: três Florestas contam como um nome só.
#[test]
fn chief_montgomery_scott_same_named_lands_count_once() {
    assert_eq!(
        chief_montgomery_scott(["Floresta", "Floresta", "Floresta"]),
        (Zone::Battlefield, 1)
    );
}

const AUDITORE_AMBUSH: &str = "Choose one or both —\n\
• Return target creature to its owner's hand.\n\
• Target player searches their library and/or graveyard for a card named Ezio, Blade of Vengeance, reveals it, and puts it into their hand. If they search their library this way, they shuffle.";

/// P0 conjura Auditore Ambush no segundo modo, mirando P1. O cemitério de P1
/// tem "Ezio, Blade of Vengeance" se `ezio_in_graveyard`, senão um "Outro
/// Card". Devolve (zona do card do cemitério, mão de P1, card do cemitério
/// está na mão de P1).
fn auditore_ambush(ezio_in_graveyard: bool) -> (Zone, usize, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    let name = if ezio_in_graveyard {
        "Ezio, Blade of Vengeance"
    } else {
        "Outro Card"
    };
    let card = s.add_creature_to_graveyard(P1, name, 3, 2).id();
    let spell = s
        .add_spell_to_hand(P0, "Auditore Ambush", false)
        .with_mana_cost(free())
        .from_oracle_text(AUDITORE_AMBUSH)
        .id();
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        st.all_card_names = vec!["Ezio, Blade of Vengeance".to_string()].into();
    }
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ModeChoice { .. } => GameAction::SelectModes { indices: vec![1] },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let needle = format!("{card:?}");
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&needle))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (
        st.objects[&card].zone,
        st.players[1].hand.len(),
        st.players[1].hand.contains(&card),
    )
}

/// CR 701.23a: P1 procura no cemitério o card com o nome e o põe na mão.
#[test]
fn auditore_ambush_target_player_finds_ezio_in_their_graveyard() {
    assert_eq!(auditore_ambush(true), (Zone::Hand, 1, true));
}

/// Controle: um card de outro nome fica no cemitério.
#[test]
fn auditore_ambush_leaves_a_card_with_another_name() {
    assert_eq!(auditore_ambush(false), (Zone::Graveyard, 0, false));
}

/// CR 701.23a + CR 701.24a: com o Ezio no grimório de P1, ele vai para a mão
/// e, como P1 procurou no grimório, o grimório é embaralhado.
#[test]
fn auditore_ambush_searching_the_library_shuffles_it() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (1..=12).map(|i| format!("B{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    s.with_library_top(P1, &refs);
    let ezio = s.add_card_to_library_top(P1, "Ezio, Blade of Vengeance");
    let spell = s
        .add_spell_to_hand(P0, "Auditore Ambush", false)
        .with_mana_cost(free())
        .from_oracle_text(AUDITORE_AMBUSH)
        .id();
    let mut runner = s.build();
    runner.state_mut().all_card_names = vec!["Ezio, Blade of Vengeance".to_string()].into();
    let rest_before: Vec<ObjectId> = runner.state().players[1]
        .library
        .iter()
        .copied()
        .filter(|id| *id != ezio)
        .collect();
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ModeChoice { .. } => GameAction::SelectModes { indices: vec![1] },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let needle = format!("{ezio:?}");
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&needle))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    assert!(
        st.players[1].hand.contains(&ezio),
        "Ezio vai para a mão de P1"
    );
    let rest_after: Vec<ObjectId> = st.players[1].library.iter().copied().collect();
    assert_eq!(rest_after.len(), rest_before.len());
    assert_ne!(rest_after, rest_before, "o grimório foi embaralhado");
}

const THE_MIMEOPLASM: &str = "As The Mimeoplasm enters, you may exile two creature cards from graveyards. If you do, it enters as a copy of one of those cards with a number of additional +1/+1 counters on it equal to the power of the other card.";

/// P0 conjura The Mimeoplasm. Há um "Dragão" 5/5 no cemitério de P0 e, se
/// `elf_owner` for `Some`, um "Elfo" 2/1 no cemitério desse jogador.
/// Devolve (nome do Mimeoplasm, zona dele, marcadores +1/+1, zona do Dragão).
fn the_mimeoplasm(elf_owner: Option<PlayerId>) -> (String, Zone, u32, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let dragon = s.add_creature_to_graveyard(P0, "Dragão", 5, 5).id();
    let elf = elf_owner.map(|owner| s.add_creature_to_graveyard(owner, "Elfo", 2, 1).id());
    let ooze = s
        .add_creature_to_hand_from_oracle(P0, "The Mimeoplasm", 0, 0, THE_MIMEOPLASM)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, ooze), "conjura");
    drive_preferring(&mut runner, elf.unwrap_or(dragon));
    let st = runner.state();
    let obj = &st.objects[&ooze];
    (
        obj.name.clone(),
        obj.zone,
        obj.counters
            .get(&engine::types::counter::CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        st.objects[&dragon].zone,
    )
}

/// CR 707.2 + CR 614.1c: exilando o Dragão e o Elfo (do cemitério do
/// oponente), entra como cópia do Dragão com 2 marcadores (o poder do Elfo).
#[test]
fn the_mimeoplasm_copies_one_card_with_counters_from_the_others_power() {
    assert_eq!(
        the_mimeoplasm(Some(P1)),
        ("Dragão".to_string(), Zone::Battlefield, 2, Zone::Exile)
    );
}

/// Controle: com um só card de criatura nos cemitérios não dá para exilar
/// dois; entra como ele mesmo, 0/0, e morre.
#[test]
fn the_mimeoplasm_without_two_creature_cards_enters_as_itself() {
    assert_eq!(
        the_mimeoplasm(None),
        (
            "The Mimeoplasm".to_string(),
            Zone::Graveyard,
            0,
            Zone::Graveyard
        )
    );
}

const SIMULACRUM: &str = "You gain life equal to the damage dealt to you this turn. Simulacrum deals damage to target creature you control equal to the damage dealt to you this turn.";

/// P0 controla uma "Muralha" 0/5. Se `hurt`, P0 conjura antes um "Recuo"
/// que lhe causa 3 de dano. Depois conjura Simulacrum mirando a Muralha.
/// Devolve (vida de P0, dano marcado na Muralha).
fn simulacrum(hurt: bool) -> (i32, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let wall = s.add_creature(P0, "Muralha", 0, 5).id();
    let recoil = s
        .add_spell_to_hand(P0, "Recuo", true)
        .with_mana_cost(free())
        .from_oracle_text("This spell deals 3 damage to you.")
        .id();
    let spell = s
        .add_spell_to_hand(P0, "Simulacrum", true)
        .with_mana_cost(free())
        .from_oracle_text(SIMULACRUM)
        .id();
    let mut runner = s.build();
    if hurt {
        assert!(try_cast(&mut runner, recoil), "conjura o Recuo");
        resolve_stack(&mut runner);
        assert_eq!(life(&runner, P0), 17, "o Recuo causa 3 a P0");
    }
    assert!(try_cast(&mut runner, spell), "conjura Simulacrum");
    drive_preferring(&mut runner, wall);
    (
        life(&runner, P0),
        runner.state().objects[&wall].damage_marked,
    )
}

/// CR 120.1 + CR 119.3: P0 ganha a vida igual ao dano que sofreu no turno e
/// a Muralha leva o mesmo tanto.
#[test]
fn simulacrum_gains_and_redeals_the_damage_dealt_to_you_this_turn() {
    assert_eq!(simulacrum(true), (20, 3));
}

/// Controle: sem dano sofrido no turno, nada muda.
#[test]
fn simulacrum_without_damage_taken_does_nothing() {
    assert_eq!(simulacrum(false), (20, 0));
}

const Q_STACKING_THE_DECK: &str = "When Q enters, shuffle your library, then exile cards from the top of your library until you exile a nonland card. That nonland card gains \"Exile a card from your hand: Create a copy of this card. You may cast the copy. Activate only during your turn and only if this card is exiled.\"";

/// P0 conjura Q; o grimório tem dois terrenos e a "Bênção" (instantânea:
/// ganhe 2 de vida). Se `bait_in_hand`, P0 tem uma "Isca" na mão. Depois P0
/// ativa (se puder) a habilidade que a Bênção exilada ganhou e conjura a
/// cópia. Devolve (Bênção no exílio, havia ativação, vida de P0, zona da Isca).
fn q_stacking_the_deck(bait_in_hand: bool) -> (bool, bool, i32, Option<Zone>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_land_to_library_top(P0, "Terra 1");
    let blessing = s
        .add_spell_to_library_top(P0, "Bênção", true)
        .with_mana_cost(free())
        .from_oracle_text("You gain 2 life.")
        .id();
    s.add_land_to_library_top(P0, "Terra 2");
    let q = s
        .add_creature_to_hand_from_oracle(P0, "Q, Stacking the Deck", 2, 2, Q_STACKING_THE_DECK)
        .with_mana_cost(free())
        .id();
    let bait = bait_in_hand.then(|| s.add_card_to_hand(P0, "Isca"));
    let mut runner = s.build();
    assert!(try_cast(&mut runner, q), "conjura Q");
    resolve_stack(&mut runner);
    let exiled = runner.state().objects[&blessing].zone == Zone::Exile;
    let activation = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == blessing));
    let can_activate = activation.is_some();
    if let Some(action) = activation {
        runner.act(action).expect("ativa a habilidade da Bênção");
        drive_preferring(&mut runner, bait.unwrap_or(blessing));
    }
    (
        exiled,
        can_activate,
        life(&runner, P0),
        bait.map(|id| runner.state().objects[&id].zone),
    )
}

/// CR 707.12 + CR 602.5b: a Bênção exilada ganha a habilidade; exilar a Isca
/// da mão cria uma cópia, que P0 conjura (ganha 2).
#[test]
fn q_stacking_the_deck_copies_the_exiled_card_and_casts_the_copy() {
    assert_eq!(
        q_stacking_the_deck(true),
        (true, true, 22, Some(Zone::Exile))
    );
}

/// Controle: sem card na mão para exilar, a habilidade não pode ser ativada.
#[test]
fn q_stacking_the_deck_needs_a_card_in_hand_to_activate() {
    assert_eq!(q_stacking_the_deck(false), (true, false, 20, None));
}

const BLACKMAIL: &str = "Target player reveals three cards from their hand and you choose one of them. That player discards that card.";

/// P0 conjura Blackmail mirando P1, cuja mão tem os cards `hand`. Respostas
/// preferem o card de índice `wanted`. Devolve (nomes no cemitério de P1,
/// tamanho da mão de P1).
fn blackmail(hand: &[&str], wanted: usize) -> (Vec<String>, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let ids: Vec<ObjectId> = hand.iter().map(|n| s.add_card_to_hand(P1, n)).collect();
    let spell = s
        .add_spell_to_hand(P0, "Blackmail", false)
        .with_mana_cost(free())
        .from_oracle_text(BLACKMAIL)
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Blackmail");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let needle = format!("{:?}", ids[wanted]);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&needle))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let graveyard = st.players[1]
        .graveyard
        .iter()
        .map(|id| st.objects[id].name.clone())
        .collect();
    (graveyard, st.players[1].hand.len())
}

/// CR 701.20a + CR 701.9a: P1 revela três cards, P0 escolhe a "Joia" e P1 a
/// descarta; os outros ficam na mão.
#[test]
fn blackmail_discards_the_revealed_card_you_choose() {
    assert_eq!(
        blackmail(&["Pedra", "Joia", "Folha", "Galho"], 1),
        (vec!["Joia".to_string()], 3)
    );
}

/// Controle: com dois cards na mão, ambos são revelados e só o escolhido sai.
#[test]
fn blackmail_with_a_short_hand_discards_only_the_chosen_card() {
    assert_eq!(
        blackmail(&["Pedra", "Joia"], 0),
        (vec!["Pedra".to_string()], 1)
    );
}

const HOLLOW_SPECTER: &str = "Flying\nWhenever Hollow Specter deals combat damage to a player, you may pay {X}. If you do, that player reveals X cards from their hand and you choose one of them. That player discards that card.";

/// O Hollow Specter de P0 ataca P1 sem bloqueio; no gatilho P0 paga X = `x`
/// (`None` recusa o pagamento). Devolve (cemitério de P1, mão de P1).
fn hollow_specter(x: Option<u32>) -> (Vec<String>, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let ids: Vec<ObjectId> = ["Pedra", "Joia", "Folha"]
        .iter()
        .map(|n| s.add_card_to_hand(P1, n))
        .collect();
    let specter = s
        .add_creature_from_oracle(P0, "Hollow Specter", 2, 2, HOLLOW_SPECTER)
        .id();
    // Terrenos, não mana flutuante: a reserva esvazia entre passos (CR 500.5).
    for _ in 0..3 {
        s.add_basic_land(P0, engine::types::mana::ManaColor::Black);
    }
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(specter, engine::game::combat::AttackTarget::Player(P1))])
        .expect("ataca");
    // P1 não tem criaturas: o passo de bloqueio pode nem pedir declaração.
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain && st.stack.is_empty() {
            break;
        }
        if matches!(st.waiting_for, WaitingFor::DeclareBlockers { .. }) {
            runner.declare_blockers(&[]).expect("sem bloqueio");
            continue;
        }
        let actions = engine::ai_support::legal_actions(st);
        let action = match &st.waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX {
                value: x.unwrap_or(0),
            },
            WaitingFor::PayAmountChoice { .. } => GameAction::SubmitPayAmount {
                amount: x.unwrap_or(0),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ if actions
                .iter()
                .any(|a| matches!(a, GameAction::DecideOptionalEffect { .. })) =>
            {
                GameAction::DecideOptionalEffect {
                    accept: x.is_some(),
                }
            }
            _ => {
                let needle = format!("{:?}", ids[1]);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&needle))
                    .or_else(|| actions.first())
                    .cloned()
                    .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for))
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let graveyard = st.players[1]
        .graveyard
        .iter()
        .map(|id| st.objects[id].name.clone())
        .collect();
    (graveyard, st.players[1].hand.len())
}

/// CR 701.20a + CR 701.9a: pagando X = 2, P1 revela duas cartas, P0 escolhe a
/// "Joia" e P1 a descarta.
#[test]
fn hollow_specter_paying_x_discards_the_chosen_card() {
    assert_eq!(hollow_specter(Some(2)), (vec!["Joia".to_string()], 2));
}

/// Controle: recusando o pagamento, P1 não revela nem descarta nada.
#[test]
fn hollow_specter_declined_payment_discards_nothing() {
    assert_eq!(hollow_specter(None), (vec![], 3));
}

const MIND_SPIKE: &str = "Target opponent reveals each noncreature, nonland card in their hand. You choose a card revealed this way. That player discards that card. You lose 2 life. If they didn't reveal a card this way, you draw a card.";

/// P0 conjura Mind Spike mirando P1. A mão de P1 tem uma criatura, um terreno
/// e, se `with_spells`, duas mágicas ("Raio" e "Feitiço"); P0 prefere o
/// "Feitiço". Devolve (cemitério de P1 sem o próprio Mind Spike, mão de P1,
/// vida de P0, mão de P0).
fn mind_spike(with_spells: bool) -> (Vec<String>, usize, i32, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_to_hand(P1, "Urso", 2, 2);
    s.add_land_to_hand(P1, "Pântano");
    let mut wanted = None;
    if with_spells {
        s.add_spell_to_hand(P1, "Raio", true);
        wanted = Some(s.add_spell_to_hand(P1, "Feitiço", false).id());
    }
    s.add_card_to_library_top(P0, "Topo");
    let spell = s
        .add_spell_to_hand(P0, "Mind Spike", false)
        .with_mana_cost(free())
        .from_oracle_text(MIND_SPIKE)
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Mind Spike");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let needle = wanted.map(|id| format!("{id:?}")).unwrap_or_default();
                actions
                    .iter()
                    .find(|a| !needle.is_empty() && format!("{a:?}").contains(&needle))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let graveyard = st.players[1]
        .graveyard
        .iter()
        .map(|id| st.objects[id].name.clone())
        .collect();
    (
        graveyard,
        st.players[1].hand.len(),
        life(&runner, P0),
        hand_size(&runner, P0),
    )
}

/// CR 701.20a + CR 701.9a: P1 revela só as duas mágicas, P0 escolhe o
/// "Feitiço" e P1 o descarta; P0 perde 2 de vida e não compra.
#[test]
fn mind_spike_discards_the_chosen_noncreature_nonland_card() {
    assert_eq!(mind_spike(true), (vec!["Feitiço".to_string()], 3, 18, 0));
}

/// Controle: sem mágica na mão, nada é revelado nem descartado e P0 compra
/// uma carta (CR 608.2c).
#[test]
fn mind_spike_with_nothing_revealed_draws_a_card() {
    assert_eq!(mind_spike(false), (vec![], 2, 18, 1));
}

const LANTERN_FLARE: &str = "Cleave {X}{R}{W} (You may cast this spell for its cleave cost. If you do, remove the words in square brackets.)\nLantern Flare deals X damage to target creature or planeswalker and you gain X life. [X is the number of creatures you control.]";

/// P0 controla três criaturas e conjura Lantern Flare num 5/5 de P1, pelo
/// custo impresso ou (com `cleave = Some(x)`) pelo custo de cleave com X = x.
/// Devolve (dano no 5/5, vida de P0).
fn lantern_flare(cleave: Option<u32>) -> (u32, i32) {
    use engine::types::actions::AlternativeCastDecision;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for i in 0..3 {
        s.add_creature(P0, &format!("Aliado {i}"), 1, 1);
    }
    let foe = s.add_creature(P1, "Gigante", 5, 5).id();
    let flare = {
        let mut b = s.add_creature_to_hand(P0, "Lantern Flare", 0, 0);
        b.as_instant();
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        });
        b.from_oracle_text_with_keywords(&["cleave"], LANTERN_FLARE);
        b.id()
    };
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[
            ManaType::Red,
            ManaType::Red,
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    assert!(try_cast(&mut runner, flare), "conjura Lantern Flare");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::AlternativeCastChoice { .. } => GameAction::ChooseAlternativeCast {
                choice: if cleave.is_some() {
                    AlternativeCastDecision::Alternative
                } else {
                    AlternativeCastDecision::Normal
                },
            },
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX {
                value: cleave.unwrap_or(0),
            },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(foe)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("sem ação em {other:?}")),
        };
        runner.act(action).expect("ação aceita");
    }
    (
        runner.state().objects[&foe].damage_marked,
        life(&runner, P0),
    )
}

/// CR 107.3c: pelo custo impresso, X é o número de criaturas de P0 (três).
#[test]
fn lantern_flare_printed_cost_x_counts_your_creatures() {
    assert_eq!(lantern_flare(None), (3, 23));
}

/// Controle (CR 702.148a): pelo cleave a definição de X é removida e vale o X
/// pago (um).
#[test]
fn lantern_flare_cleave_uses_the_paid_x() {
    assert_eq!(lantern_flare(Some(1)), (1, 21));
}

const REALM_RAZER: &str = "When this creature enters, exile all lands.\nWhen this creature leaves the battlefield, return the exiled cards to the battlefield tapped under their owners' control.";

/// P0 conjura Realm Razer com um terreno de cada lado; se `destroy`, depois o
/// destrói com uma mágica. Devolve, para cada terreno, (zona, virado, controlador).
fn realm_razer(destroy: bool) -> Vec<(Zone, bool, PlayerId)> {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let lands = [s.add_land(P0, "Planície").id(), s.add_land(P1, "Ilha").id()];
    let razer = s
        .add_creature_to_hand_from_oracle(P0, "Realm Razer", 4, 2, REALM_RAZER)
        .with_mana_cost(free())
        .id();
    let kill = s
        .add_spell_to_hand(P0, "Destruir", true)
        .with_mana_cost(free())
        .from_oracle_text("Destroy target creature.")
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, razer), "conjura Realm Razer");
    resolve_stack(&mut runner);
    assert!(
        lands
            .iter()
            .all(|id| runner.state().objects[id].zone == Zone::Exile),
        "os terrenos foram exilados"
    );
    if destroy {
        assert!(try_cast(&mut runner, kill), "conjura a remoção");
        for _ in 0..40 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(razer)),
                },
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| panic!("sem ação em {other:?}")),
            };
            runner.act(action).expect("ação aceita");
        }
    }
    let st = runner.state();
    lands
        .iter()
        .map(|id| {
            (
                st.objects[id].zone,
                st.objects[id].tapped,
                st.objects[id].controller,
            )
        })
        .collect()
}

/// CR 607.2a + CR 110.5b: ao sair do campo, Realm Razer devolve os terrenos
/// exilados virados, cada um sob o controle do dono.
#[test]
fn realm_razer_returns_the_exiled_lands_tapped() {
    assert_eq!(
        realm_razer(true),
        vec![(Zone::Battlefield, true, P0), (Zone::Battlefield, true, P1)]
    );
}

/// Controle: enquanto Realm Razer fica no campo, os terrenos continuam exilados.
#[test]
fn realm_razer_keeps_the_lands_exiled_while_it_stays() {
    let state = realm_razer(false);
    assert!(state.iter().all(|(zone, _, _)| *zone == Zone::Exile));
}

const RADIANT_SCROLLWIELDER: &str = "Instant and sorcery spells you control have lifelink.\nAt the beginning of your upkeep, exile an instant or sorcery card at random from your graveyard. You may cast it this turn. If a spell cast this way would be put into your graveyard, exile it instead.";

/// Na manutenção de P0, o Radiant Scrollwielder exila o "Raio" do cemitério.
/// P0 conjura o Raio exilado (`from_exile`) ou um "Choque" igual da mão, mirando
/// P1. Devolve (zona da mágica conjurada, vida de P0, vida de P1).
fn radiant_scrollwielder(from_exile: bool) -> (Zone, i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::Untap);
    s.add_creature_from_oracle(P0, "Radiant Scrollwielder", 2, 4, RADIANT_SCROLLWIELDER);
    let bolt = s
        .add_spell_to_graveyard(P0, "Raio", true)
        .with_mana_cost(free())
        .from_oracle_text("Raio deals 2 damage to target player.")
        .id();
    let shock = s
        .add_spell_to_hand(P0, "Choque", true)
        .with_mana_cost(free())
        .from_oracle_text("Choque deals 2 damage to target player.")
        .id();
    let mut runner = s.build();
    runner.pass_both_players();
    resolve_stack(&mut runner);
    assert_eq!(
        runner.state().objects[&bolt].zone,
        Zone::Exile,
        "o Raio foi exilado"
    );
    let spell = if from_exile { bolt } else { shock };
    assert!(try_cast(&mut runner, spell), "conjura a mágica");
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("sem ação em {other:?}")),
        };
        runner.act(action).expect("ação aceita");
    }
    (
        runner.state().objects[&spell].zone,
        life(&runner, P0),
        life(&runner, P1),
    )
}

/// CR 614.1a + CR 702.15b: conjurado do exílio, o Raio causa 2 com vínculo
/// vital e volta para o exílio em vez do cemitério.
#[test]
fn radiant_scrollwielder_recast_spell_has_lifelink_and_is_exiled() {
    assert_eq!(radiant_scrollwielder(true), (Zone::Exile, 22, 18));
}

/// Controle: uma mágica conjurada da mão também tem vínculo vital, mas não foi
/// conjurada "this way" e vai para o cemitério.
#[test]
fn radiant_scrollwielder_hand_spell_goes_to_the_graveyard() {
    assert_eq!(radiant_scrollwielder(false), (Zone::Graveyard, 22, 18));
}

const BLIM: &str = "Flying\nWhenever Blim, Comedic Genius deals combat damage to a player, that player gains control of target permanent you control. Then each player loses life and discards cards equal to the number of permanents they control but don't own.";

/// P0 ataca P1 com Blim (1/1, voar) e escolhe a "Pedra" como alvo do gatilho.
/// Cada jogador começa com duas cartas na mão. Se `borrowed`, P0 já controla
/// um terreno de P1. Devolve (vida de P0, mão de P0, vida de P1, mão de P1).
fn blim(borrowed: bool) -> (i32, usize, i32, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.add_card_to_hand(p, "Carta A");
        s.add_card_to_hand(p, "Carta B");
    }
    let blim = s
        .add_creature_from_oracle(P0, "Blim, Comedic Genius", 1, 1, BLIM)
        .id();
    let rock = s.add_land(P0, "Pedra").id();
    let foreign = s.add_land(P1, "Emprestado").id();
    let mut runner = s.build();
    if borrowed {
        let obj = runner
            .state_mut()
            .objects
            .get_mut(&foreign)
            .expect("terreno");
        obj.base_controller = Some(P0);
        obj.controller = P0;
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(blim, engine::game::combat::AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain && st.stack.is_empty() {
            break;
        }
        if matches!(st.waiting_for, WaitingFor::DeclareBlockers { .. }) {
            runner.declare_blockers(&[]).expect("sem bloqueio");
            continue;
        }
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(rock)),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for)),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    assert_eq!(
        st.objects[&rock].controller, P1,
        "P1 ganha o controle da Pedra"
    );
    (
        st.players[0].life,
        st.players[0].hand.len(),
        st.players[1].life,
        st.players[1].hand.len(),
    )
}

/// CR 510.2 + CR 701.9a: P1 sofre 1 de combate, ganha a Pedra e então perde 1
/// vida e descarta 1 carta (controla uma permanente que não é dela); P0 não
/// controla nada alheio e fica intacto.
#[test]
fn blim_damaged_player_loses_and_discards_per_foreign_permanent() {
    assert_eq!(blim(false), (20, 2, 18, 1));
}

/// Controle: "they" é cada jogador — P0, controlando um terreno de P1, também
/// perde 1 vida e descarta 1 carta.
#[test]
fn blim_each_player_counts_their_own_foreign_permanents() {
    assert_eq!(blim(true), (19, 1, 18, 1));
}

const ECSTATIC_BEAUTY: &str = "Exile the top three cards of your library. You may play those cards until end of turn. Put four time counters on each of those cards that has suspend.";

/// P0 conjura Ecstatic Beauty com três cards no topo do grimório; se
/// `with_suspend`, o do meio ("Suspensa") tem suspender 2—{R}. Devolve, para
/// cada um dos três, (zona, marcadores de tempo).
fn ecstatic_beauty(with_suspend: bool) -> Vec<(Zone, u32)> {
    use engine::types::counter::CounterType;
    use engine::types::keywords::Keyword;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bottom = s.add_spell_to_library_top(P0, "Comum B", false).id();
    let mut middle = s.add_spell_to_library_top(P0, "Suspensa", false);
    if with_suspend {
        middle.with_keyword(Keyword::Suspend {
            count: 2,
            cost: ManaCost::Cost {
                generic: 0,
                shards: vec![ManaCostShard::Red],
            },
        });
    }
    let middle = middle.id();
    let top = s.add_spell_to_library_top(P0, "Comum A", false).id();
    let spell = s
        .add_spell_to_hand(P0, "Ecstatic Beauty", false)
        .with_mana_cost(free())
        .from_oracle_text(ECSTATIC_BEAUTY)
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Ecstatic Beauty");
    resolve_stack(&mut runner);
    let st = runner.state();
    [top, middle, bottom]
        .iter()
        .map(|id| {
            let obj = &st.objects[id];
            (
                obj.zone,
                obj.counters.get(&CounterType::Time).copied().unwrap_or(0),
            )
        })
        .collect()
}

/// CR 122.1 + CR 702.62b: só o card exilado que tem suspender recebe os quatro
/// marcadores de tempo (e fica suspenso); os outros dois ficam sem marcador.
#[test]
fn ecstatic_beauty_puts_time_counters_on_the_exiled_suspend_card() {
    assert_eq!(
        ecstatic_beauty(true),
        vec![(Zone::Exile, 0), (Zone::Exile, 4), (Zone::Exile, 0)]
    );
}

/// Controle: sem card com suspender entre os exilados, nenhum recebe marcador.
#[test]
fn ecstatic_beauty_without_suspend_cards_puts_no_counters() {
    assert_eq!(
        ecstatic_beauty(false),
        vec![(Zone::Exile, 0), (Zone::Exile, 0), (Zone::Exile, 0)]
    );
}

const LIEGE_OF_THE_TANGLE: &str = "Trample\nWhenever this creature deals combat damage to a player, you may choose any number of target lands you control and put an awakening counter on each of them. Each of those lands is an 8/8 green Elemental creature for as long as it has an awakening counter on it. They're still lands.";

/// P0 ataca P1 com Liege of the Tangle (8/8, atropelar). P0 controla três
/// Florestas; se `accept`, aceita o gatilho e escolhe as duas primeiras. Devolve,
/// para cada Floresta, (é criatura, é terreno, ainda é Floresta, é Elemental,
/// poder, resistência, marcadores de despertar).
fn liege_of_the_tangle(accept: bool) -> Vec<(bool, bool, bool, bool, i32, i32, u32)> {
    use engine::types::card_type::CoreType;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let liege = s
        .add_creature_from_oracle(P0, "Liege of the Tangle", 8, 8, LIEGE_OF_THE_TANGLE)
        .id();
    let forests: Vec<ObjectId> = ["Floresta A", "Floresta B", "Floresta C"]
        .iter()
        .map(|name| s.add_land(P0, name).with_subtypes(vec!["Forest"]).id())
        .collect();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(liege, engine::game::combat::AttackTarget::Player(P1))])
        .expect("ataca");
    let mut picks = forests[..2].to_vec().into_iter();
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain && st.stack.is_empty() {
            break;
        }
        if matches!(st.waiting_for, WaitingFor::DeclareBlockers { .. }) {
            runner.declare_blockers(&[]).expect("sem bloqueio");
            continue;
        }
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: picks
                        .next()
                        .filter(|_| accept)
                        .map(engine::types::ability::TargetRef::Object),
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for)),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    assert_eq!(st.players[1].life, 12, "P1 sofre 8 de combate");
    forests
        .iter()
        .map(|id| {
            let obj = &st.objects[id];
            let has_sub = |name: &str| obj.card_types.subtypes.iter().any(|s| s == name);
            (
                obj.card_types.core_types.contains(&CoreType::Creature),
                obj.card_types.core_types.contains(&CoreType::Land),
                has_sub("Forest"),
                has_sub("Elemental"),
                obj.power.unwrap_or(0),
                obj.toughness.unwrap_or(0),
                obj.counters
                    .get(&CounterType::Generic("awakening".to_string()))
                    .copied()
                    .unwrap_or(0),
            )
        })
        .collect()
}

/// CR 205.1b + CR 611.2b: as duas Florestas escolhidas recebem um marcador de
/// despertar e viram criaturas Elementais 8/8 que continuam terrenos (e
/// Florestas); a terceira, não escolhida, segue só terreno.
#[test]
fn liege_of_the_tangle_awakens_the_chosen_lands_into_8_8_creatures() {
    let animated = (true, true, true, true, 8, 8, 1);
    assert_eq!(
        liege_of_the_tangle(true),
        vec![animated, animated, (false, true, true, false, 0, 0, 0)]
    );
}

/// Controle: recusando o gatilho, nenhuma Floresta recebe marcador nem vira
/// criatura.
#[test]
fn liege_of_the_tangle_declined_awakens_nothing() {
    let plain = (false, true, true, false, 0, 0, 0);
    assert_eq!(liege_of_the_tangle(false), vec![plain, plain, plain]);
}

const TIMECRAFTING: &str = "Choose one —\n• Remove X time counters from target permanent or suspended card.\n• Put X time counters on target permanent with a time counter on it or suspended card.";

/// P0 conjura Timecrafting com X = 2 no modo `mode`. Há um card suspenso com 3
/// marcadores de tempo, o "Relógio" (permanente com 1 marcador de tempo) e o
/// "Comum" (permanente sem marcador). O modo 0 mira o card suspenso; o modo 1, o
/// Relógio. Devolve (marcadores no suspenso, marcadores no Relógio, o Comum foi
/// oferecido como alvo).
fn timecrafting(mode: usize) -> (u32, u32, bool) {
    use engine::types::keywords::Keyword;
    use engine::types::mana::ManaCostShard;
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let suspended = s
        .add_spell_to_exile(P0, "Suspensa", false)
        .with_keyword(Keyword::Suspend {
            count: 3,
            cost: ManaCost::Cost {
                generic: 0,
                shards: vec![ManaCostShard::Red],
            },
        })
        .id();
    s.with_counter(suspended, CounterType::Time, 3);
    let clock = s.add_creature(P0, "Relógio", 1, 1).id();
    s.with_counter(clock, CounterType::Time, 1);
    let plain = s.add_creature(P0, "Comum", 1, 1).id();
    let spell = s
        .add_spell_to_hand(P0, "Timecrafting", true)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Red],
            generic: 0,
        })
        .from_oracle_text(TIMECRAFTING)
        .id();
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[ManaType::Red, ManaType::Colorless, ManaType::Colorless],
    );
    assert!(try_cast(&mut runner, spell), "conjura Timecrafting");
    let wanted = if mode == 0 { suspended } else { clock };
    let mut plain_offered = false;
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::ModeChoice { .. } => GameAction::SelectModes {
                indices: vec![mode],
            },
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 2 },
            WaitingFor::TargetSelection { .. } => {
                plain_offered = engine::ai_support::legal_actions(st).iter().any(|a| {
                    matches!(a, GameAction::ChooseTarget { target: Some(engine::types::ability::TargetRef::Object(id)) } if *id == plain)
                });
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(wanted)),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for)),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let time = |id: &ObjectId| {
        st.objects[id]
            .counters
            .get(&CounterType::Time)
            .copied()
            .unwrap_or(0)
    };
    (time(&suspended), time(&clock), plain_offered)
}

/// CR 107.3a + CR 702.62b: o primeiro modo remove X = 2 dos 3 marcadores de
/// tempo do card suspenso; qualquer permanente é alvo legal.
#[test]
fn timecrafting_removes_x_time_counters_from_a_suspended_card() {
    assert_eq!(timecrafting(0), (1, 1, true));
}

/// CR 122.1: o segundo modo põe X = 2 marcadores no Relógio. Controle: uma
/// permanente sem marcador de tempo não é alvo legal desse modo.
#[test]
fn timecrafting_puts_x_time_counters_only_on_a_permanent_with_one() {
    assert_eq!(timecrafting(1), (3, 3, false));
}

const UNEXPLAINED_ABSENCE: &str = "For each player, exile up to one target nonland permanent that player controls. For each permanent exiled this way, its controller cloaks the top card of their library. (To cloak a card, put it onto the battlefield face down as a 2/2 creature with ward {2}. Turn it face up any time for its mana cost if it's a creature card.)";

/// P0 conjura Unexplained Absence. P0 controla o "Totem" e P1 a "Fera"; cada
/// um tem um card no topo do grimório. Se `both`, mira as duas permanentes;
/// senão só a Fera. Devolve, para P0 e P1, (a permanente foi exilada, o topo do
/// grimório entrou virado para baixo sob o controle do próprio jogador).
fn unexplained_absence(both: bool) -> [(bool, bool); 2] {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let totem = s.add_creature(P0, "Totem", 1, 1).id();
    let beast = s.add_creature(P1, "Fera", 3, 3).id();
    let tops = [
        s.add_card_to_library_top(P0, "Topo P0"),
        s.add_card_to_library_top(P1, "Topo P1"),
    ];
    let spell = s
        .add_spell_to_hand(P0, "Unexplained Absence", true)
        .with_mana_cost(free())
        .from_oracle_text(UNEXPLAINED_ABSENCE)
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Unexplained Absence");
    let picks = if both {
        vec![totem, beast]
    } else {
        vec![beast]
    };
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            // Cada jogador tem a sua vaga de alvo: escolhe a permanente desejada
            // que a vaga atual aceitar, ou deixa a vaga vazia.
            WaitingFor::TargetSelection { .. } => {
                let legal = engine::ai_support::legal_actions(st);
                let target = picks.iter().copied().find(|id| {
                    legal.iter().any(|a| {
                        matches!(a, GameAction::ChooseTarget { target: Some(TargetRef::Object(o)) } if o == id)
                    })
                });
                GameAction::ChooseTarget {
                    target: target.map(TargetRef::Object),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for)),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let cloaked = |id: &ObjectId, player: PlayerId| {
        let obj = &st.objects[id];
        obj.zone == Zone::Battlefield && obj.face_down && obj.controller == player
    };
    [
        (
            st.objects[&totem].zone == Zone::Exile,
            cloaked(&tops[0], P0),
        ),
        (
            st.objects[&beast].zone == Zone::Exile,
            cloaked(&tops[1], P1),
        ),
    ]
}

/// CR 701.58a + CR 608.2c: só a Fera de P1 é exilada, e é P1 (o controlador
/// dela) quem encoberta o topo do próprio grimório; P0 não encoberta nada.
#[test]
fn unexplained_absence_exiled_permanents_controller_cloaks() {
    assert_eq!(unexplained_absence(false), [(false, false), (true, true)]);
}

/// Controle: mirando uma permanente de cada jogador, cada um encoberta o topo
/// do próprio grimório.
#[test]
fn unexplained_absence_each_controller_cloaks_their_own_top_card() {
    assert_eq!(unexplained_absence(true), [(true, true), (true, true)]);
}

const WILD_SHAPE: &str = "Choose one. Until end of turn, target creature you control has that base power and toughness, becomes that creature type, and gains that ability.\n• 1/3 Turtle with hexproof.\n• 1/5 Spider with reach.\n• 3/3 Elephant with trample.";

/// P0 conjura Wild Shape no modo `mode` mirando o Urso (2/2 Bear). Devolve, para
/// o Urso, (poder, resistência, é Bear, tem o tipo do modo, tem a habilidade do
/// modo) logo após a resolução e, se `next_turn`, na manutenção seguinte.
fn wild_shape(mode: usize, next_turn: bool) -> (i32, i32, bool, bool, bool) {
    use engine::types::keywords::Keyword;
    let (subtype, keyword) = [
        ("Turtle", Keyword::Hexproof),
        ("Spider", Keyword::Reach),
        ("Elephant", Keyword::Trample),
    ][mode]
        .clone();
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s
        .add_creature(P0, "Urso", 2, 2)
        .with_subtypes(vec!["Bear"])
        .id();
    let spell = s
        .add_spell_to_hand(P0, "Wild Shape", true)
        .with_mana_cost(free())
        .from_oracle_text(WILD_SHAPE)
        .id();
    let mut runner = s.build();
    // O catálogo de tipos de criatura vem do banco de cartas em produção.
    runner.state_mut().all_creature_types = ["Bear", "Turtle", "Spider", "Elephant"]
        .iter()
        .map(|t| t.to_string())
        .collect();
    assert!(try_cast(&mut runner, spell), "conjura Wild Shape");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::ModeChoice { .. } => GameAction::SelectModes {
                indices: vec![mode],
            },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(bear)),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for)),
        };
        runner.act(action).expect("ação aceita");
    }
    if next_turn {
        let start = runner.state().turn_number;
        for _ in 0..80 {
            let st = runner.state();
            if st.turn_number > start && st.phase == Phase::Upkeep {
                break;
            }
            match &st.waiting_for {
                WaitingFor::DeclareAttackers { .. } => {
                    runner.declare_attackers(&[]).expect("sem ataque");
                }
                WaitingFor::DeclareBlockers { .. } => {
                    runner.declare_blockers(&[]).expect("sem bloqueio");
                }
                _ => {
                    runner.act(GameAction::PassPriority).expect("passa");
                }
            }
        }
        assert!(
            runner.state().turn_number > start,
            "chega ao turno seguinte"
        );
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let obj = &runner.state().objects[&bear];
    (
        obj.power.unwrap_or_default(),
        obj.toughness.unwrap_or_default(),
        obj.card_types.subtypes.iter().any(|t| t == "Bear"),
        obj.card_types.subtypes.iter().any(|t| t == subtype),
        obj.has_keyword(&keyword),
    )
}

/// CR 700.2 + CR 613.4b + CR 205.3m: o modo escolhido dá ao alvo a força e
/// resistência base 1/5, o tipo Spider no lugar de Bear e alcance.
#[test]
fn wild_shape_spider_mode_sets_base_pt_type_and_reach() {
    assert_eq!(wild_shape(1, false), (1, 5, false, true, true));
}

/// CR 700.2: cada modo leva os próprios valores (Elefante 3/3 com atropelar).
/// Controle: o efeito dura até o fim do turno; no turno seguinte o Urso volta a
/// ser 2/2 Bear, sem o tipo nem a habilidade do modo.
#[test]
fn wild_shape_elephant_mode_ends_at_end_of_turn() {
    assert_eq!(wild_shape(2, false), (3, 3, false, true, true));
    assert_eq!(wild_shape(2, true), (2, 2, true, false, false));
}

const SUDDEN_SUBSTITUTION: &str = "Split second (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)\nExchange control of target noncreature spell and target creature. Then the spell's controller may choose new targets for it.";

/// O Raio de P1 (3 de dano a qualquer alvo) está na pilha mirando o Urso de P0.
/// P0 conjura Sudden Substitution mirando o Raio e o Urso (`own_creature`) ou o
/// Lobo de P1. Quem receber a escolha aceita e redireciona o Raio para P1.
/// Devolve (quem decide o "may", quem escolhe os novos alvos, vida de P1,
/// controlador do Urso, zona do Urso).
fn sudden_substitution(own_creature: bool) -> (PlayerId, Option<PlayerId>, i32, PlayerId, Zone) {
    use engine::game::zones::create_object;
    use engine::parser::oracle::parse_oracle_text;
    use engine::types::ability::{ResolvedAbility, TargetRef};
    use engine::types::card_type::CoreType;
    use engine::types::game_state::{CastingVariant, StackEntry, StackEntryKind};
    use engine::types::identifiers::CardId;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let wolf = s.add_creature(P1, "Lobo", 2, 2).id();
    let spell = s
        .add_spell_to_hand(P0, "Sudden Substitution", true)
        .with_mana_cost(free())
        .from_oracle_text_with_keywords(&["Split second"], SUDDEN_SUBSTITUTION)
        .id();
    let mut runner = s.build();
    let bolt = parse_oracle_text(
        "Lightning Bolt deals 3 damage to any target.",
        "Lightning Bolt",
        &[],
        &["Instant".to_string()],
        &[],
    );
    let bolt_id = create_object(
        runner.state_mut(),
        CardId(77),
        P1,
        "Lightning Bolt".to_string(),
        Zone::Stack,
    );
    runner
        .state_mut()
        .objects
        .get_mut(&bolt_id)
        .unwrap()
        .card_types
        .core_types = vec![CoreType::Instant];
    let bolt_ability = ResolvedAbility::new(
        bolt.abilities[0].effect.as_ref().clone(),
        vec![TargetRef::Object(bear)],
        bolt_id,
        P1,
    );
    runner.state_mut().stack.push_back(StackEntry {
        id: bolt_id,
        source_id: bolt_id,
        controller: P1,
        kind: StackEntryKind::Spell {
            card_id: CardId(77),
            ability: Some(Box::new(bolt_ability)),
            casting_variant: CastingVariant::Normal,
            actual_mana_spent: 0,
        },
    });
    let creature = if own_creature { bear } else { wolf };
    assert!(try_cast(&mut runner, spell), "conjura Sudden Substitution");
    let mut picks = vec![bolt_id, creature].into_iter();
    let mut may_player = None;
    let mut retarget_player = None;
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                may_player = Some(*player);
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::RetargetChoice { player, .. } => {
                retarget_player = Some(*player);
                GameAction::RetargetSpell {
                    new_targets: vec![Some(TargetRef::Player(P1))],
                }
            }
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: picks.next().map(TargetRef::Object),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("estado inesperado: {other:?}"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (
        may_player.expect("o \"may\" é oferecido"),
        retarget_player,
        st.players[1].life,
        st.objects[&bear].controller,
        st.objects[&bear].zone,
    )
}

/// CR 701.12a + CR 115.7d + CR 608.2d: P0 passa a controlar o Raio e P1 o Urso;
/// o novo controlador do Raio (P0) decide e escolhe o novo alvo, P1 (3 de dano).
#[test]
fn sudden_substitution_new_spell_controller_chooses_new_targets() {
    assert_eq!(
        sudden_substitution(true),
        (P0, Some(P0), 17, P1, Zone::Battlefield)
    );
}

/// CR 701.12b — controle: Raio e Lobo já são de P1, nada é trocado; o
/// controlador do Raio continua sendo P1, então é P1 quem recebe a escolha.
#[test]
fn sudden_substitution_same_controller_keeps_the_choice_with_that_player() {
    let (may_player, retarget_player, _, bear_controller, _) = sudden_substitution(false);
    assert_eq!(
        (may_player, retarget_player, bear_controller),
        (P1, Some(P1), P0)
    );
}

// ---------------------------------------------------------------------------
// Arvinox, the Mind Flail
// ---------------------------------------------------------------------------

const ARVINOX: &str = "Arvinox isn't a creature unless you control three or more permanents you don't own.\nAt the beginning of your end step, exile the bottom card of each opponent's library face down. For as long as those cards remain exiled, you may look at them, you may cast permanent spells from among them, and you may spend mana as though it were mana of any color to cast those spells.";

/// O fundo da biblioteca de P1 é `bottom` (um Urso {1}{G} ou um Raio
/// instantâneo); o topo é outro card. Na etapa final de P0, o Arvinox exila o
/// fundo virado para baixo. Devolve (id do fundo, id do topo, runner).
fn arvinox_end_step(bottom_is_creature: bool) -> (ObjectId, ObjectId, GameRunner) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    let arvinox = s
        .add_creature(P0, "Arvinox, the Mind Flail", 3, 3)
        .from_oracle_text(ARVINOX)
        .id();
    let bottom = if bottom_is_creature {
        s.add_creature_to_library_top(P1, "Grizzly Bears", 2, 2)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Green],
                generic: 1,
            })
            .id()
    } else {
        s.add_spell_to_library_top(P1, "Shock", true)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Red],
                generic: 0,
            })
            .id()
    };
    let top = s.add_card_to_library_top(P1, "Topo");
    for i in 0..3 {
        s.add_card_to_library_top(P0, &format!("Biblioteca {i}"));
    }
    let mut runner = s.build();
    let _ = arvinox;
    runner.advance_to_end_step();
    resolve_stack(&mut runner);
    (bottom, top, runner)
}

/// CR 611.3a: com menos de três permanentes de outros donos, o Arvinox não é
/// criatura.
#[test]
fn arvinox_is_not_a_creature_without_three_stolen_permanents() {
    use engine::types::card_type::CoreType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let arvinox = s
        .add_creature(P0, "Arvinox, the Mind Flail", 3, 3)
        .from_oracle_text(ARVINOX)
        .id();
    let stolen: Vec<ObjectId> = (0..3)
        .map(|i| s.add_creature(P1, &format!("Roubado {i}"), 1, 1).id())
        .collect();
    let mut runner = s.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let is_creature = |runner: &GameRunner| {
        runner.state().objects[&arvinox]
            .card_types
            .core_types
            .contains(&CoreType::Creature)
    };
    assert!(
        !is_creature(&runner),
        "sem permanentes alheios, não é criatura"
    );
    for (n, id) in stolen.iter().enumerate() {
        let obj = runner.state_mut().objects.get_mut(id).unwrap();
        obj.controller = P0;
        obj.base_controller = Some(P0);
        runner.state_mut().layers_dirty.mark_full();
        engine::game::layers::evaluate_layers(runner.state_mut());
        assert_eq!(is_creature(&runner), n == 2, "{} roubado(s)", n + 1);
    }
}

/// CR 401.2 + CR 406.3: o fundo (não o topo) da biblioteca do oponente vai
/// para o exílio virado para baixo; P0 pode olhá-lo, o dono não.
#[test]
fn arvinox_exiles_the_bottom_card_face_down_and_lets_its_controller_look() {
    let (bottom, top, runner) = arvinox_end_step(true);
    let st = runner.state();
    assert_eq!(st.objects[&bottom].zone, Zone::Exile);
    assert!(st.objects[&bottom].face_down);
    assert_eq!(st.objects[&top].zone, Zone::Library);
    assert!(
        seen_by(&runner, P0, bottom),
        "P0 pode olhar a carta exilada"
    );
    assert!(
        !seen_by(&runner, P1, bottom),
        "o dono não vê a carta virada para baixo"
    );
}

/// Leva o jogo até a fase principal do próximo turno de P0.
fn to_next_main_of_p0(runner: &mut GameRunner) {
    let start = runner.state().turn_number;
    for _ in 0..200 {
        let st = runner.state();
        if st.turn_number > start + 1
            && st.active_player == P0
            && st.phase == Phase::PreCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
}

/// CR 601.2a + CR 609.4b: no turno seguinte, P0 conjura o Urso exilado pagando
/// com mana azul (mana como se fosse de qualquer cor).
#[test]
fn arvinox_casts_an_exiled_permanent_paying_with_any_color() {
    let (bottom, _, mut runner) = arvinox_end_step(true);
    to_next_main_of_p0(&mut runner);
    assert_eq!(runner.state().objects[&bottom].zone, Zone::Exile);
    give_mana(&mut runner, 0, &[ManaType::Blue, ManaType::Blue]);
    assert!(
        try_cast(&mut runner, bottom),
        "o Urso exilado pode ser conjurado"
    );
    resolve_stack(&mut runner);
    let obj = &runner.state().objects[&bottom];
    assert_eq!((obj.zone, obj.controller), (Zone::Battlefield, P0));
}

/// Controle: um instantâneo exilado pode ser olhado, mas não conjurado (só
/// mágicas de permanente).
#[test]
fn arvinox_cannot_cast_an_exiled_instant() {
    let (bottom, _, mut runner) = arvinox_end_step(false);
    assert!(seen_by(&runner, P0, bottom), "P0 olha também o instantâneo");
    to_next_main_of_p0(&mut runner);
    give_mana(&mut runner, 0, &[ManaType::Red]);
    assert!(
        !try_cast(&mut runner, bottom),
        "instantâneo não é mágica de permanente"
    );
    assert_eq!(runner.state().objects[&bottom].zone, Zone::Exile);
}

// ---------------------------------------------------------------------------
// Rogue Class
// ---------------------------------------------------------------------------

const ROGUE_CLASS: &str = "(Gain the next level as a sorcery to add its ability.)\nWhenever a creature you control deals combat damage to a player, exile the top card of that player's library face down. You may look at it for as long as it remains exiled.\n{1}{U}{B}: Level 2\nCreatures you control have menace.\n{2}{U}{B}: Level 3\nYou may play cards exiled with this Class, and you may spend mana as though it were mana of any color to cast those spells.";

/// O Urso de P0 ataca P1 sem bloqueio. Com a Rogue Class (`with_class`), o
/// topo da biblioteca de P1 vai para o exílio virado para baixo. Devolve (zona
/// do topo, virado, P0 vê, P1 vê).
fn rogue_class(with_class: bool) -> (Zone, bool, bool, bool) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    if with_class {
        s.add_enchantment_from_oracle(P0, "Rogue Class", ROGUE_CLASS)
            .with_subtypes(vec!["Class"]);
    }
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let top = s.add_card_to_library_top(P1, "Topo de P1");
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("ataca");
    resolve_stack(&mut runner);
    for _ in 0..10 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    resolve_stack(&mut runner);
    let obj = &runner.state().objects[&top];
    (
        obj.zone,
        obj.face_down,
        seen_by(&runner, P0, top),
        seen_by(&runner, P1, top),
    )
}

/// CR 406.3: o dano de combate exila o topo de P1 virado para baixo, e P0 pode
/// olhá-lo enquanto estiver exilado; P1 não.
#[test]
fn rogue_class_lets_its_controller_look_at_the_face_down_card() {
    assert_eq!(rogue_class(true), (Zone::Exile, true, true, false));
}

/// Controle: sem a Rogue Class, nada é exilado.
#[test]
fn rogue_class_absent_exiles_nothing() {
    assert_eq!(rogue_class(false).0, Zone::Library);
}

// ---------------------------------------------------------------------------
// Intet, the Dreamer
// ---------------------------------------------------------------------------

const INTET: &str = "Flying\nWhenever Intet deals combat damage to a player, you may pay {2}{U}. If you do, exile the top card of your library face down. You may look at that card for as long as it remains exiled. You may play that card without paying its mana cost for as long as Intet remains on the battlefield.";

/// Intet ataca P1 sem bloqueio; P0 tem três Ilhas e `pay` decide o "may pay".
/// Depois do combate, P0 tenta jogar de graça o Urso {1}{G} que estava no topo.
/// Devolve (zona do Urso antes de jogar, P0 o vê, P1 o vê, zona do Urso no fim).
fn intet(pay: bool) -> (Zone, bool, bool, Zone) {
    use engine::game::combat::AttackTarget;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let intet = s
        .add_creature(P0, "Intet, the Dreamer", 6, 6)
        .from_oracle_text_with_keywords(&["Flying"], INTET)
        .id();
    for _ in 0..3 {
        s.add_basic_land(P0, engine::types::mana::ManaColor::Blue);
    }
    s.add_card_to_library_top(P0, "Fundo");
    let bear = s
        .add_creature_to_library_top(P0, "Grizzly Bears", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(intet, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..60 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let action = actions
                    .iter()
                    .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept } if *accept == pay))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    let before = runner.state().objects[&bear].zone;
    let (p0_sees, p1_sees) = (seen_by(&runner, P0, bear), seen_by(&runner, P1, bear));
    let _ = try_cast(&mut runner, bear);
    resolve_stack(&mut runner);
    (before, p0_sees, p1_sees, runner.state().objects[&bear].zone)
}

/// CR 406.3 + CR 118.9: pagando {2}{U}, o topo vai para o exílio virado para
/// baixo, P0 pode olhá-lo (P1 não) e jogá-lo sem pagar o custo de mana.
#[test]
fn intet_exiles_face_down_lets_its_controller_look_and_play_it_free() {
    assert_eq!(intet(true), (Zone::Exile, true, false, Zone::Battlefield));
}

/// Controle: sem pagar, nada é exilado e o Urso continua na biblioteca.
#[test]
fn intet_unpaid_exiles_nothing() {
    let (before, _, _, after) = intet(false);
    assert_eq!((before, after), (Zone::Library, Zone::Library));
}

// ---------------------------------------------------------------------------
// Dire Fleet Daredevil
// ---------------------------------------------------------------------------

const DIRE_FLEET_DAREDEVIL: &str = "First strike\nWhen this creature enters, exile target instant or sorcery card from an opponent's graveyard. You may cast it this turn, and mana of any type can be spent to cast that spell. If that spell would be put into a graveyard, exile it instead.";

/// P0 conjura o Daredevil (grátis), cuja entrada exila o Shock do cemitério de
/// P1. Com `cast_shock`, P0 conjura o Shock pagando {U} e mira P1. Devolve
/// (zona do Shock após o gatilho, vida de P1, zona final do Shock).
fn dire_fleet_daredevil(cast_shock: bool) -> (Zone, i32, Zone) {
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let daredevil = s
        .add_creature_to_hand_from_oracle(P0, "Dire Fleet Daredevil", 2, 1, DIRE_FLEET_DAREDEVIL)
        .with_mana_cost(free())
        .id();
    let shock = s
        .add_spell_to_graveyard(P1, "Shock", true)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .from_oracle_text("Shock deals 2 damage to any target.")
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, daredevil));
    resolve_stack(&mut runner);
    let after_trigger = runner.state().objects[&shock].zone;
    if cast_shock {
        give_mana(&mut runner, 0, &[ManaType::Blue]);
        assert!(
            try_cast(&mut runner, shock),
            "o Shock exilado pode ser conjurado"
        );
        for _ in 0..10 {
            match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => {
                    runner
                        .act(GameAction::ChooseTarget {
                            target: Some(TargetRef::Player(P1)),
                        })
                        .expect("mira P1");
                }
                _ => break,
            }
        }
        resolve_stack(&mut runner);
    }
    (
        after_trigger,
        life(&runner, P1),
        runner.state().objects[&shock].zone,
    )
}

/// CR 609.4b + CR 614.1a: o Shock exilado é conjurado com mana azul, causa 2 de
/// dano e, em vez de ir ao cemitério, volta ao exílio.
#[test]
fn dire_fleet_daredevil_casts_the_stolen_spell_and_exiles_it_after() {
    assert_eq!(dire_fleet_daredevil(true), (Zone::Exile, 18, Zone::Exile));
}

/// Controle: sem conjurar, o Shock só fica exilado e P1 não perde vida.
#[test]
fn dire_fleet_daredevil_without_casting_only_exiles() {
    assert_eq!(dire_fleet_daredevil(false), (Zone::Exile, 20, Zone::Exile));
}

/// Controle (CR 611.2a): a permissão vale só "neste turno"; no turno seguinte de
/// P0 o Shock exilado já não pode ser conjurado.
#[test]
fn dire_fleet_daredevil_permission_ends_with_the_turn() {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let daredevil = s
        .add_creature_to_hand_from_oracle(P0, "Dire Fleet Daredevil", 2, 1, DIRE_FLEET_DAREDEVIL)
        .with_mana_cost(free())
        .id();
    let shock = s
        .add_spell_to_graveyard(P1, "Shock", true)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .from_oracle_text("Shock deals 2 damage to any target.")
        .id();
    for _ in 0..3 {
        s.add_card_to_library_top(P0, "Filler");
        s.add_card_to_library_top(P1, "Filler");
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, daredevil));
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&shock].zone, Zone::Exile);
    to_next_main_of_p0(&mut runner);
    give_mana(&mut runner, 0, &[ManaType::Red]);
    assert!(
        !try_cast(&mut runner, shock),
        "a permissão terminou com o turno"
    );
}

// ---------------------------------------------------------------------------
// Jacob Hauken, Inspector // Hauken's Insight
// ---------------------------------------------------------------------------

const JACOB_HAUKEN: &str = "{T}: Draw a card, then exile a card from your hand face down. You may look at that card for as long as it remains exiled. You may pay {4}{U}{U}. If you do, transform Jacob Hauken.";

const HAUKENS_INSIGHT: &str = "At the beginning of your upkeep, exile the top card of your library face down. You may look at that card for as long as it remains exiled.\nOnce during each of your turns, you may play a land or cast a spell from among the cards exiled with this permanent without paying its mana cost.";

fn green_bear_cost() -> ManaCost {
    use engine::types::mana::ManaCostShard;
    ManaCost::Cost {
        shards: vec![ManaCostShard::Green],
        generic: 1,
    }
}

/// CR 406.3: Jacob compra o Urso do topo e, com a mão só com ele, o exila virado
/// para baixo; P0 pode olhá-lo e P1 não.
#[test]
fn jacob_hauken_exiles_the_drawn_card_face_down_and_lets_its_controller_look() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let jacob = s
        .add_creature_from_oracle(P0, "Jacob Hauken, Inspector", 0, 2, JACOB_HAUKEN)
        .id();
    s.add_card_to_library_top(P0, "Filler");
    let bear = s
        .add_creature_to_library_top(P0, "Grizzly Bears", 2, 2)
        .with_mana_cost(green_bear_cost())
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: jacob,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa Jacob");
    resolve_stack(&mut runner);
    let obj = &runner.state().objects[&bear];
    assert_eq!(
        (
            obj.zone,
            obj.face_down,
            seen_by(&runner, P0, bear),
            seen_by(&runner, P1, bear)
        ),
        (Zone::Exile, true, true, false)
    );
}

/// Hauken's Insight com P0 na fase principal e, na biblioteca de P0 (de cima
/// para baixo): Urso A, carta comum, Urso B, carta comum e enchimento. Avança
/// até a fase principal do próximo turno de P0 (`turns` vezes).
fn haukens_insight(turns: usize) -> (ObjectId, ObjectId, GameRunner) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Hauken's Insight", HAUKENS_INSIGHT);
    for _ in 0..3 {
        s.add_card_to_library_top(P0, "Filler");
        s.add_card_to_library_top(P1, "Filler");
    }
    s.add_card_to_library_top(P1, "Filler");
    s.add_card_to_library_top(P0, "Drawn Y");
    let bear_b = s
        .add_creature_to_library_top(P0, "Bear B", 2, 2)
        .with_mana_cost(green_bear_cost())
        .id();
    s.add_card_to_library_top(P0, "Drawn X");
    let bear_a = s
        .add_creature_to_library_top(P0, "Bear A", 2, 2)
        .with_mana_cost(green_bear_cost())
        .id();
    let mut runner = s.build();
    for _ in 0..turns {
        to_next_main_of_p0(&mut runner);
    }
    (bear_a, bear_b, runner)
}

/// CR 406.3 + CR 118.9: na manutenção o Urso A vai ao exílio virado para baixo,
/// P0 pode olhá-lo e, na fase principal, conjurá-lo sem pagar o custo.
#[test]
fn haukens_insight_exiles_face_down_on_upkeep_and_casts_it_free() {
    let (bear_a, _, mut runner) = haukens_insight(1);
    let obj = &runner.state().objects[&bear_a];
    assert_eq!(
        (
            obj.zone,
            obj.face_down,
            seen_by(&runner, P0, bear_a),
            seen_by(&runner, P1, bear_a)
        ),
        (Zone::Exile, true, true, false)
    );
    assert!(try_cast(&mut runner, bear_a), "conjura o Urso A sem mana");
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&bear_a].zone, Zone::Battlefield);
}

/// Controle (CR 601.2a): só uma vez por turno — com dois Ursos exilados, o
/// segundo não pode ser conjurado no mesmo turno.
#[test]
fn haukens_insight_allows_only_one_free_play_per_turn() {
    let (bear_a, bear_b, mut runner) = haukens_insight(2);
    assert_eq!(runner.state().objects[&bear_b].zone, Zone::Exile);
    assert!(try_cast(&mut runner, bear_a), "o primeiro é grátis");
    resolve_stack(&mut runner);
    assert!(
        !try_cast(&mut runner, bear_b),
        "o segundo no mesmo turno, não"
    );
    assert_eq!(runner.state().objects[&bear_b].zone, Zone::Exile);
}

// ---------------------------------------------------------------------------
// Dead Man's Chest
// ---------------------------------------------------------------------------

const DEAD_MANS_CHEST: &str = "Enchant creature an opponent controls\nWhen enchanted creature dies, exile cards equal to its power from the top of its owner's library. You may cast spells from among those cards for as long as they remain exiled, and mana of any type can be spent to cast them.";

/// A aura de P0 encanta o Invasor 2/2 de P1; P0 destrói o Invasor. Biblioteca
/// de P1 (de cima para baixo): Urso, Floresta, Terceira, enchimento. Devolve
/// (Urso, Floresta, Terceira, runner).
fn dead_mans_chest() -> (ObjectId, ObjectId, ObjectId, GameRunner) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let invader = s.add_creature(P1, "Invasor", 2, 2).id();
    let chest = s
        .add_enchantment_from_oracle(P0, "Dead Man's Chest", DEAD_MANS_CHEST)
        .with_subtypes(vec!["Aura"])
        .id();
    let ruin = s
        .add_spell_to_hand(P0, "Ruína", true)
        .with_mana_cost(free())
        .from_oracle_text("Destroy target creature.")
        .id();
    for i in 0..3 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let third = s.add_card_to_library_top(P1, "Terceira");
    let forest = s.add_land_to_library_top(P1, "Forest").id();
    let bear = s
        .add_creature_to_library_top(P1, "Grizzly Bears", 2, 2)
        .with_mana_cost(green_bear_cost())
        .id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), chest, invader);
    assert!(try_cast(&mut runner, ruin));
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&invader].zone, Zone::Graveyard);
    (bear, forest, third, runner)
}

/// CR 108.3 + CR 609.4b: morrendo o Invasor (poder 2), as duas cartas do topo
/// da biblioteca do dono vão ao exílio; P0 conjura o Urso pagando com azul.
#[test]
fn dead_mans_chest_exiles_by_power_from_the_owners_library_and_casts_with_any_mana() {
    let (bear, forest, third, mut runner) = dead_mans_chest();
    let zones = |r: &GameRunner, id: ObjectId| r.state().objects[&id].zone;
    assert_eq!(
        (
            zones(&runner, bear),
            zones(&runner, forest),
            zones(&runner, third)
        ),
        (Zone::Exile, Zone::Exile, Zone::Library)
    );
    give_mana(&mut runner, 0, &[ManaType::Blue, ManaType::Blue]);
    assert!(
        try_cast(&mut runner, bear),
        "o Urso exilado pode ser conjurado"
    );
    resolve_stack(&mut runner);
    let obj = &runner.state().objects[&bear];
    assert_eq!((obj.zone, obj.controller), (Zone::Battlefield, P0));
}

/// Controle (CR 305.1): a permissão é de conjurar mágicas — a Floresta exilada
/// não pode ser jogada.
#[test]
fn dead_mans_chest_does_not_let_a_land_be_played() {
    let (_, forest, _, mut runner) = dead_mans_chest();
    let card_id = runner.state().objects[&forest].card_id;
    assert!(runner
        .act(GameAction::PlayLand {
            object_id: forest,
            card_id,
        })
        .is_err());
    assert_eq!(runner.state().objects[&forest].zone, Zone::Exile);
}

// ---------------------------------------------------------------------------
// Alaundo the Seer
// ---------------------------------------------------------------------------

const ALAUNDO: &str = "{T}: Draw a card, then exile a card from your hand and put a number of time counters on it equal to its mana value. It gains \"When the last time counter is removed from this card, if it's exiled, you may cast it without paying its mana cost. If you cast a creature spell this way, it gains haste until end of turn.\" Then remove a time counter from each other card you own in exile.";

fn one_green() -> ManaCost {
    use engine::types::mana::ManaCostShard;
    ManaCost::Cost {
        shards: vec![ManaCostShard::Green],
        generic: 0,
    }
}

fn time_counters(runner: &GameRunner, object: ObjectId) -> u32 {
    use engine::types::counter::CounterType;
    runner.state().objects[&object]
        .counters
        .get(&CounterType::Time)
        .copied()
        .unwrap_or(0)
}

fn activate_alaundo(runner: &mut GameRunner, alaundo: ObjectId, exiled: ObjectId) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: alaundo,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa Alaundo");
    drive_preferring(runner, exiled);
}

/// P0 controla Alaundo e tem no exílio uma carta "Velha" com 3 marcadores de
/// tempo. O grimório de P0 (de cima para baixo): Urso A ({G}), enchimento,
/// Elfo B ({G}), enchimento.
fn alaundo_scenario() -> (ObjectId, ObjectId, ObjectId, ObjectId, GameRunner) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let alaundo = s
        .add_creature_from_oracle(P0, "Alaundo the Seer", 3, 5, ALAUNDO)
        .id();
    let old = s.add_creature_to_exile(P0, "Old", 1, 1).id();
    s.with_counter(old, CounterType::Time, 3);
    for _ in 0..3 {
        s.add_card_to_library_top(P0, "Filler");
        s.add_card_to_library_top(P1, "Filler");
    }
    let elf = s
        .add_creature_to_library_top(P0, "Elf B", 1, 1)
        .with_mana_cost(one_green())
        .id();
    s.add_card_to_library_top(P0, "Drawn");
    let bear = s
        .add_creature_to_library_top(P0, "Bear A", 2, 2)
        .with_mana_cost(one_green())
        .id();
    (alaundo, old, bear, elf, s.build())
}

/// CR 122.1 + CR 608.2c: Alaundo exila o Urso comprado com 1 marcador (seu
/// valor de mana) e tira um marcador de cada OUTRA carta de P0 no exílio — a
/// Velha vai a 2, o Urso fica com 1.
#[test]
fn alaundo_exiles_with_counters_and_ticks_only_the_other_exiled_cards() {
    let (alaundo, old, bear, _, mut runner) = alaundo_scenario();
    activate_alaundo(&mut runner, alaundo, bear);
    assert_eq!(runner.state().objects[&bear].zone, Zone::Exile);
    assert_eq!(
        (time_counters(&runner, bear), time_counters(&runner, old)),
        (1, 2)
    );
}

// ---------------------------------------------------------------------------
// Intercessor's Arrest
// ---------------------------------------------------------------------------

const INTERCESSORS_ARREST: &str = "Enchant permanent\nEnchanted permanent can't attack, block, or crew Vehicles. Its activated abilities can't be activated unless they're mana abilities.";

const PUMPER: &str = "{T}: Add {G}.\n{1}: This creature gets +1/+1 until end of turn.";

/// P0 controla "Bombeador" ({T}: Add {G}; {1}: +1/+1), com {1} na reserva;
/// quando `arrested`, a Aura de P1 o encanta.
fn intercessors_arrest(arrested: bool) -> (ObjectId, GameRunner) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_enchantment_from_oracle(P1, "Intercessor's Arrest", INTERCESSORS_ARREST)
        .with_subtypes(vec!["Aura"])
        .id();
    let host = s.add_creature_from_oracle(P0, "Pumper", 1, 1, PUMPER).id();
    let mut runner = s.build();
    if arrested {
        engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
        flush_layers(&mut runner);
    }
    give_mana(&mut runner, 0, &[ManaType::Colorless]);
    (host, runner)
}

fn activate(runner: &mut GameRunner, source: ObjectId, index: usize) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .is_ok()
}

/// CR 602.5 + CR 605.1a: encantado, o Bombeador não ativa o +1/+1, mas a
/// habilidade de mana continua livre; e ele não pode atacar (CR 508.1c).
#[test]
fn intercessors_arrest_stops_non_mana_abilities_and_attacks() {
    use engine::game::combat::AttackTarget;
    let (host, mut runner) = intercessors_arrest(true);
    assert!(!activate(&mut runner, host, 1), "o +1/+1 está proibido");
    assert!(activate(&mut runner, host, 0), "a habilidade de mana, não");
    runner.advance_to_combat();
    assert!(runner
        .declare_attackers(&[(host, AttackTarget::Player(P1))])
        .is_err());
}

/// Controle: sem a Aura, o mesmo +1/+1 é ativado.
#[test]
fn intercessors_arrest_absent_the_pump_activates() {
    let (host, mut runner) = intercessors_arrest(false);
    assert!(activate(&mut runner, host, 1), "sem a Aura, ativa");
}

// ---------------------------------------------------------------------------
// Soul Separator
// ---------------------------------------------------------------------------

const SOUL_SEPARATOR: &str = "{5}, {T}, Sacrifice this artifact: Exile target creature card from your graveyard. Create a token that's a copy of that card, except it's 1/1, it's a Spirit in addition to its other types, and it has flying. Create a black Zombie creature token with power equal to that card's power and toughness equal to that card's toughness.";

/// P0 ativa Soul Separator mirando "Morto" (P/T dados) no cemitério. Devolve
/// (P/T da ficha Zumbi, P/T e voar da cópia Espírito, zona do Morto).
fn soul_separator(power: i32, toughness: i32) -> ((i32, i32), (i32, i32, bool), Zone) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let separator = s
        .add_artifact_from_oracle(P0, "Soul Separator", SOUL_SEPARATOR)
        .id();
    let dead = s
        .add_creature_to_graveyard(P0, "Dead", power, toughness)
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Colorless; 5]);
    assert!(activate(&mut runner, separator, 0), "ativa Soul Separator");
    drive_preferring(&mut runner, dead);
    flush_layers(&mut runner);
    let tokens: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.is_token && o.zone == Zone::Battlefield && o.controller == P0)
        .collect();
    let zombie = tokens
        .iter()
        .find(|o| o.name == "Zombie")
        .expect("ficha Zumbi");
    let spirit = tokens
        .iter()
        .find(|o| o.name == "Dead")
        .expect("cópia Espírito");
    (
        (zombie.power.unwrap_or(-1), zombie.toughness.unwrap_or(-1)),
        (
            spirit.power.unwrap_or(-1),
            spirit.toughness.unwrap_or(-1),
            spirit.has_keyword(&Keyword::Flying),
        ),
        runner.state().objects[&dead].zone,
    )
}

/// CR 111.3 + CR 707.9b: o Zumbi copia P/T da carta exilada (3/2); a cópia
/// vira 1/1 com voar.
#[test]
fn soul_separator_zombie_takes_the_exiled_cards_power_and_toughness() {
    assert_eq!(soul_separator(3, 2), ((3, 2), (1, 1, true), Zone::Exile));
}

/// Controle: outra carta (5/1) dá outro Zumbi — o P/T não é fixo.
#[test]
fn soul_separator_zombie_follows_a_different_card() {
    assert_eq!(soul_separator(5, 1).0, (5, 1));
}

// ---------------------------------------------------------------------------
// Tarmogoyf token (Tarmogoyf Nest, Disa the Restless)
// ---------------------------------------------------------------------------

const TARMOGOYF_NEST: &str = "Enchant land\nEnchanted land has \"{1}{G}, {T}: Create a Tarmogoyf token.\" (It's a {1}{G} Lhurgoyf creature with \"Tarmogoyf's power is equal to the number of card types among cards in all graveyards and its toughness is equal to that number plus 1.\")";

const DISA_THE_RESTLESS: &str = "Whenever a Lhurgoyf permanent card is put into your graveyard from anywhere other than the battlefield, put it onto the battlefield.\nWhenever one or more creatures you control deal combat damage to a player, create a Tarmogoyf token.";

/// P/T das fichas Tarmogoyf de P0 no campo.
fn tarmogoyf_tokens(runner: &mut GameRunner) -> Vec<(i32, i32)> {
    flush_layers(runner);
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.is_token && o.zone == Zone::Battlefield && o.name == "Tarmogoyf")
        .map(|o| (o.power.unwrap_or(-1), o.toughness.unwrap_or(-1)))
        .collect()
}

/// P0 tem uma Floresta com Tarmogoyf Nest e paga {1}{G} para criar a ficha. No
/// cemitério de P1 há uma criatura e, se `with_land`, também um terreno.
fn tarmogoyf_nest(with_land: bool) -> Vec<(i32, i32)> {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let nest = s
        .add_enchantment_from_oracle(P0, "Tarmogoyf Nest", TARMOGOYF_NEST)
        .with_subtypes(vec!["Lhurgoyf", "Aura"])
        .id();
    let forest = s.add_basic_land(P0, ManaColor::Green);
    s.add_creature_to_graveyard(P1, "Dead", 1, 1);
    if with_land {
        s.add_land_to_graveyard(P1, "Wasteland");
    }
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), nest, forest);
    flush_layers(&mut runner);
    give_mana(&mut runner, 0, &[ManaType::Green, ManaType::Colorless]);
    let index = runner.state().objects[&forest]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("Tarmogoyf"))
        .expect("a Floresta ganha a habilidade da Aura");
    assert!(activate(&mut runner, forest, index), "ativa a habilidade");
    resolve_stack(&mut runner);
    tarmogoyf_tokens(&mut runner)
}

/// CR 111.3 + CR 604.3: com só uma criatura nos cemitérios (um tipo), a ficha
/// é 1/2.
#[test]
fn tarmogoyf_nest_token_counts_card_types_in_graveyards() {
    assert_eq!(tarmogoyf_nest(false), vec![(1, 2)]);
}

/// Controle: criatura e terreno nos cemitérios (dois tipos) dão 2/3.
#[test]
fn tarmogoyf_nest_token_grows_with_another_card_type() {
    assert_eq!(tarmogoyf_nest(true), vec![(2, 3)]);
}

/// CR 510.2 + CR 603.2: Disa causa dano de combate a P1 e cria uma ficha
/// Tarmogoyf; com criatura e terreno nos cemitérios, ela é 2/3.
#[test]
fn disa_creates_a_tarmogoyf_token_on_combat_damage() {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let disa = s
        .add_creature_from_oracle(P0, "Disa the Restless", 5, 6, DISA_THE_RESTLESS)
        .id();
    s.add_creature_to_graveyard(P1, "Dead", 1, 1);
    s.add_land_to_graveyard(P1, "Wasteland");
    let mut runner = s.build();
    assert!(tarmogoyf_tokens(&mut runner).is_empty());
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(disa, AttackTarget::Player(P1))])
        .expect("ataca");
    // P1 não tem criaturas: o combate segue até o segundo principal.
    for _ in 0..40 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain && st.stack.is_empty() {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    assert_eq!(tarmogoyf_tokens(&mut runner), vec![(2, 3)]);
}

// ---------------------------------------------------------------------------
// The Aesir Escape Valhalla
// ---------------------------------------------------------------------------

const AESIR_ESCAPE_VALHALLA: &str = "(As this Saga enters and after your draw step, add a lore counter.)\nI — Exile a permanent card from your graveyard. You gain life equal to its mana value.\nII — Put a number of +1/+1 counters on target creature you control equal to the mana value of the exiled card.\nIII — Return this Saga and the exiled card to their owner's hand.";

/// P0 tem a Saga no campo (sem marcadores), "Grande" (valor de mana `mv`) no
/// cemitério e um Urso. Cada etapa de compra de P0 põe um marcador de saga:
/// joga três turnos de P0. Devolve (vida ganha no I, marcadores +1/+1 no Urso
/// após o II, zona do Grande e da Saga após o III).
fn aesir_escape_valhalla(mv: u32) -> (i32, u32, Zone, Zone) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let saga = s
        .add_creature(P0, "The Aesir Escape Valhalla", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(AESIR_ESCAPE_VALHALLA)
        .id();
    let big = s
        .add_creature_to_graveyard(P0, "Big", 4, 4)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: mv,
        })
        .id();
    let bear = s.add_creature(P0, "Bear", 2, 2).id();
    for _ in 0..8 {
        s.add_card_to_library_top(P0, "Filler");
        s.add_card_to_library_top(P1, "Filler");
    }
    let mut runner = s.build();
    let life = runner.state().players[0].life;
    to_next_main_of_p0(&mut runner);
    assert_eq!(
        runner.state().objects[&big].zone,
        Zone::Exile,
        "capítulo I exila"
    );
    let gained = runner.state().players[0].life - life;
    to_next_main_of_p0(&mut runner);
    let counters = runner.state().objects[&bear]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    to_next_main_of_p0(&mut runner);
    (
        gained,
        counters,
        runner.state().objects[&big].zone,
        runner.state().objects[&saga].zone,
    )
}

/// CR 714.2b + CR 607.2a: o capítulo I exila o Grande (valor 4) e dá 4 de vida,
/// o II põe 4 marcadores no Urso e o III devolve a Saga e o Grande à mão.
#[test]
fn aesir_escape_valhalla_returns_the_saga_and_the_exiled_card() {
    assert_eq!(aesir_escape_valhalla(4), (4, 4, Zone::Hand, Zone::Hand));
}

/// Controle: com valor de mana 2, vida e marcadores acompanham o valor.
#[test]
fn aesir_escape_valhalla_follows_the_exiled_cards_mana_value() {
    let (gained, counters, _, _) = aesir_escape_valhalla(2);
    assert_eq!((gained, counters), (2, 2));
}

// ---------------------------------------------------------------------------
// Vivien's Invocation — "Look at the top seven cards of your library. You may
// put a creature card from among them onto the battlefield. Put the rest on the
// bottom of your library in a random order. When a creature is put onto the
// battlefield this way, it deals damage equal to its power to target creature
// an opponent controls."
// ---------------------------------------------------------------------------

const VIVIENS_INVOCATION: &str = "Look at the top seven cards of your library. You may put a creature card from among them onto the battlefield. Put the rest on the bottom of your library in a random order. When a creature is put onto the battlefield this way, it deals damage equal to its power to target creature an opponent controls.";

/// P0 conjura Vivien's Invocation; entre as sete do topo há uma criatura com
/// vínculo com a vida de poder `power` (ou nenhuma, com `None`). P1 controla
/// uma 1/9. Devolve (dano na criatura de P1, vida de P0, zona da criatura).
fn viviens_invocation(power: Option<i32>) -> (u32, i32, Option<Zone>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Vivien's Invocation", false, VIVIENS_INVOCATION)
        .with_mana_cost(free())
        .id();
    let wall = s.add_creature(P1, "Muralha", 1, 9).id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let beast = power.map(|power| {
        s.add_creature_to_library_top(P0, "Fera", power, power)
            .with_keyword(engine::types::keywords::Keyword::Lifelink)
            .id()
    });
    for i in 0..3 {
        s.add_card_to_library_top(P0, &format!("Topo {i}"));
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Vivien's Invocation");
    drive_preferring(&mut runner, beast.unwrap_or(wall));
    let st = runner.state();
    (
        st.objects[&wall].damage_marked,
        st.players[0].life,
        beast.map(|beast| st.objects[&beast].zone),
    )
}

/// CR 603.12 + CR 120.1: a criatura posta no campo causa dano igual ao seu
/// poder à criatura do oponente; ela é a fonte, então o vínculo com a vida conta.
#[test]
fn viviens_invocation_creature_deals_damage_equal_to_its_power() {
    assert_eq!(
        viviens_invocation(Some(4)),
        (4, 24, Some(Zone::Battlefield))
    );
}

/// Controle: outro poder, outro dano.
#[test]
fn viviens_invocation_damage_follows_the_creatures_power() {
    assert_eq!(
        viviens_invocation(Some(2)),
        (2, 22, Some(Zone::Battlefield))
    );
}

/// Controle: sem criatura entre as sete, nada entra e o gatilho não dispara.
#[test]
fn viviens_invocation_without_a_creature_deals_no_damage() {
    assert_eq!(viviens_invocation(None), (0, 20, None));
}

// ---------------------------------------------------------------------------
// Denry Klin, Editor in Chief — "Whenever a nontoken creature you control
// enters, if Denry Klin has counters on it, put the same number of each kind of
// counter on that creature."
// ---------------------------------------------------------------------------

const DENRY_KLIN: &str = "Denry Klin enters with your choice of a +1/+1, first strike, or vigilance counter on it.\nWhenever a nontoken creature you control enters, if Denry Klin has counters on it, put the same number of each kind of counter on that creature.";

/// Denry Klin está no campo com `plus` marcadores +1/+1 e `stun` de atordoamento;
/// P0 conjura um Urso 2/2. Devolve (+1/+1 no Urso, atordoamento no Urso,
/// +1/+1 no Denry).
fn denry_klin(plus: u32, stun: u32) -> (u32, u32, u32) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let denry = s
        .add_creature_from_oracle(P0, "Denry Klin, Editor in Chief", 2, 2, DENRY_KLIN)
        .id();
    s.with_counter(denry, CounterType::Plus1Plus1, plus);
    s.with_counter(denry, CounterType::Stun, stun);
    let bear = s
        .add_creature_to_hand(P0, "Urso", 2, 2)
        .with_mana_cost(free())
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, bear), "conjura o Urso");
    resolve_stack(&mut runner);
    let st = runner.state();
    let count =
        |id: ObjectId, kind: CounterType| st.objects[&id].counters.get(&kind).copied().unwrap_or(0);
    (
        count(bear, CounterType::Plus1Plus1),
        count(bear, CounterType::Stun),
        count(denry, CounterType::Plus1Plus1),
    )
}

/// CR 122.8: o Urso recebe o mesmo número de cada tipo de marcador do Denry,
/// e o Denry fica com os dele.
#[test]
fn denry_klin_copies_each_kind_of_counter_onto_the_entering_creature() {
    assert_eq!(denry_klin(2, 1), (2, 1, 2));
}

/// Controle: outra quantidade, outra cópia.
#[test]
fn denry_klin_copies_the_counts_it_has() {
    assert_eq!(denry_klin(1, 0), (1, 0, 1));
}

/// Controle: CR 603.4 — sem marcadores no Denry, o gatilho não resolve nada.
#[test]
fn denry_klin_without_counters_gives_nothing() {
    assert_eq!(denry_klin(0, 0), (0, 0, 0));
}

// ---------------------------------------------------------------------------
// The Eleventh Doctor — "Whenever The Eleventh Doctor deals combat damage to a
// player, you may exile a card from your hand with a number of time counters
// on it equal to its mana value. If it doesn't have suspend, it gains suspend."
// ---------------------------------------------------------------------------

const THE_ELEVENTH_DOCTOR: &str = "Whenever The Eleventh Doctor deals combat damage to a player, you may exile a card from your hand with a number of time counters on it equal to its mana value. If it doesn't have suspend, it gains suspend.\n{2}: Target creature with power 3 or less can't be blocked this turn.";

/// O Doctor ataca sem bloqueio; P0 aceita (ou recusa) o gatilho e escolhe a
/// carta de valor de mana 3 da mão (há outra, de valor 1). Devolve (zona da
/// carta, marcadores de tempo nela, se ela tem suspend).
fn eleventh_doctor(accept: bool) -> (Zone, u32, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::counter::CounterType;
    use engine::types::keywords::KeywordKind;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let doctor = s
        .add_creature_from_oracle(P0, "The Eleventh Doctor", 3, 2, THE_ELEVENTH_DOCTOR)
        .id();
    let chosen = s
        .add_spell_to_hand(P0, "Feitiço Escolhido", false)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    s.add_spell_to_hand(P0, "Feitiço Isca", false)
        .with_mana_cost(ManaCost::generic(1));
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(doctor, AttackTarget::Player(P1))])
        .expect("ataca");
    let mut offered = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueios");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                offered = true;
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("decide o gatilho");
            }
            WaitingFor::EffectZoneChoice { .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![chosen],
                    })
                    .expect("escolhe a carta");
            }
            // Antes do gatilho, passar avança o combate até o dano.
            WaitingFor::Priority { .. } if offered && runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pedido inesperado: {other:?}"),
        }
    }
    assert!(offered, "o gatilho opcional do Doctor é oferecido");
    let st = runner.state();
    let card = &st.objects[&chosen];
    (
        card.zone,
        card.counters.get(&CounterType::Time).copied().unwrap_or(0),
        engine::game::keywords::object_has_effective_keyword_kind(st, chosen, KeywordKind::Suspend),
    )
}

/// CR 122.1 + CR 702.62a: a carta escolhida vai para o exílio com 3 marcadores
/// de tempo (o valor de mana dela) e, sem suspend, ganha suspend.
#[test]
fn the_eleventh_doctor_suspends_the_chosen_card() {
    assert_eq!(eleventh_doctor(true), (Zone::Exile, 3, true));
}

/// Controle: recusado o gatilho, a carta fica na mão, sem marcadores.
#[test]
fn the_eleventh_doctor_declined_leaves_the_card_in_hand() {
    assert_eq!(eleventh_doctor(false), (Zone::Hand, 0, false));
}

// ---------------------------------------------------------------------------
// Primal Adversary — "When this creature enters, you may pay {1}{G} any number
// of times. When you pay this cost one or more times, put that many +1/+1
// counters on this creature, then up to that many target lands you control
// become 3/3 Wolf creatures with haste that are still lands."
// ---------------------------------------------------------------------------

const PRIMAL_ADVERSARY: &str = "Trample\nWhen this creature enters, you may pay {1}{G} any number of times. When you pay this cost one or more times, put that many +1/+1 counters on this creature, then up to that many target lands you control become 3/3 Wolf creatures with haste that are still lands.";

/// P0 conjura o Adversary (custo zerado) com {G}{G}{G}{G} na reserva, paga
/// {1}{G} `times` vezes e escolhe como alvo os terrenos de `picks`. Devolve
/// (marcadores +1/+1 no Adversary, (P/R, haste, ainda terreno) de cada um dos
/// três terrenos de P0).
fn primal_adversary(
    times: u32,
    picks: usize,
) -> (u32, Vec<(Option<i32>, Option<i32>, bool, bool)>) {
    use engine::types::card_type::CoreType;
    use engine::types::counter::CounterType;
    use engine::types::keywords::Keyword;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let lands: Vec<ObjectId> = (0..3)
        .map(|_| s.add_basic_land(P0, ManaColor::Green))
        .collect();
    let adversary = s
        .add_creature_to_hand_from_oracle(P0, "Primal Adversary", 4, 3, PRIMAL_ADVERSARY)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Green; 4]);
    assert!(try_cast(&mut runner, adversary), "conjura");
    let mut chosen = lands.iter().copied().take(picks);
    let mut paid = false;
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: times > 0 }
            }
            WaitingFor::PayAmountChoice { .. } => {
                paid = true;
                GameAction::SubmitPayAmount { amount: times }
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: chosen.next().map(engine::types::ability::TargetRef::Object),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("pedido inesperado: {other:?}"),
        };
        runner.act(action).expect("responde");
    }
    assert_eq!(paid, times > 0, "o pagamento só é pedido se P0 aceita");
    let st = runner.state();
    let counters = st.objects[&adversary]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    let lands = lands
        .iter()
        .map(|id| {
            let land = &st.objects[id];
            (
                land.power,
                land.toughness,
                land.has_keyword(&Keyword::Haste),
                land.card_types.core_types.contains(&CoreType::Land),
            )
        })
        .collect();
    (counters, lands)
}

/// CR 603.12 + CR 205.1b: pago duas vezes, o Adversary ganha dois marcadores e
/// os dois terrenos escolhidos viram Lobos 3/3 com haste que seguem terrenos;
/// o terceiro fica como estava.
#[test]
fn primal_adversary_paid_twice_animates_two_lands() {
    let (counters, lands) = primal_adversary(2, 2);
    assert_eq!(counters, 2);
    assert_eq!(
        lands,
        vec![
            (Some(3), Some(3), true, true),
            (Some(3), Some(3), true, true),
            (None, None, false, true),
        ]
    );
}

/// Controle: sem pagar, nada acontece.
#[test]
fn primal_adversary_unpaid_does_nothing() {
    let (counters, lands) = primal_adversary(0, 2);
    assert_eq!(counters, 0);
    assert!(lands.iter().all(|land| *land == (None, None, false, true)));
}

// ---------------------------------------------------------------------------
// Bloatfly Swarm
// ---------------------------------------------------------------------------

const BLOATFLY_SWARM: &str = "Flying\nThis creature enters with five +1/+1 counters on it.\nIf damage would be dealt to this creature while it has a +1/+1 counter on it, prevent that damage, remove that many +1/+1 counters from it, then give each player a rad counter for each +1/+1 counter removed this way.";

/// O Enxame está em jogo com 5 marcadores +1/+1 e P0 conjura uma mágica que
/// causa `damage` de dano a ele. Devolve os marcadores +1/+1 que sobram, o dano
/// marcado, a zona do Enxame e os marcadores de radiação de P0 e P1.
fn bloatfly_swarm(damage: u32) -> (u32, u32, Zone, u32, u32) {
    use engine::types::ability::TargetRef;
    use engine::types::player::PlayerCounterKind;
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let swarm = s
        .add_creature_from_oracle(P0, "Bloatfly Swarm", 0, 0, BLOATFLY_SWARM)
        .id();
    s.with_counter(swarm, CounterType::Plus1Plus1, 5);
    let bolt = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Raio",
            true,
            &format!("Raio deals {damage} damage to target creature."),
        )
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, bolt), "conjura o Raio");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(swarm)),
                    })
                    .expect("mira o Enxame");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    let st = runner.state();
    let obj = &st.objects[&swarm];
    (
        obj.counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        obj.damage_marked,
        obj.zone,
        st.players[0].player_counter(&PlayerCounterKind::Rad),
        st.players[1].player_counter(&PlayerCounterKind::Rad),
    )
}

/// CR 615.5 + CR 122.1: 3 de dano é prevenido, saem 3 marcadores +1/+1 e cada
/// jogador recebe 3 marcadores de radiação.
#[test]
fn bloatfly_swarm_turns_prevented_damage_into_rad_counters() {
    assert_eq!(bloatfly_swarm(3), (2, 0, Zone::Battlefield, 3, 3));
}

/// Controle: com 7 de dano só há 5 marcadores para tirar, então cada jogador
/// recebe 5 (os removidos), não 7; o Enxame vira 0/0 e morre (CR 704.5f).
#[test]
fn bloatfly_swarm_rad_counters_follow_the_counters_actually_removed() {
    assert_eq!(bloatfly_swarm(7), (0, 0, Zone::Graveyard, 5, 5));
}

// ---------------------------------------------------------------------------
// Stitcher Geralf
// ---------------------------------------------------------------------------

const STITCHER_GERALF: &str = "{2}{U}, {T}: Each player mills three cards. Exile up to two creature cards put into graveyards this way. Create an X/X blue Zombie creature token, where X is the total power of the cards exiled this way.";

/// P0 ativa Geralf. No topo do grimório de P0 há um Urso 2/2 e, quando
/// `giant`, um Gigante 4/4; no de P1, um Ogro 3/3. P0 escolhe exilar o Gigante
/// e o Ogro quando puder. Devolve (zona do Urso, zona do Gigante ou None, zona
/// do Ogro, P/T da ficha Zombie de P0).
fn stitcher_geralf(giant: bool) -> (Zone, Option<Zone>, Zone, Option<(i32, i32)>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5"]);
    s.with_library_top(P1, &["B1", "B2", "B3", "B4", "B5"]);
    let bear = s.add_creature_to_library_top(P0, "Urso", 2, 2).id();
    let giant = giant.then(|| s.add_creature_to_library_top(P0, "Gigante", 4, 4).id());
    let ogre = s.add_creature_to_library_top(P1, "Ogro", 3, 3).id();
    let geralf = s
        .add_creature_from_oracle(P0, "Stitcher Geralf", 3, 4, STITCHER_GERALF)
        .id();
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[ManaType::Blue, ManaType::Blue, ManaType::Blue],
    );
    runner
        .act(GameAction::ActivateAbility {
            source_id: geralf,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa Geralf");
    let wanted: Vec<String> = giant
        .into_iter()
        .chain([ogre])
        .map(|id| format!("{id:?}"))
        .collect();
    for _ in 0..80 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let names = |a: &GameAction| {
                    let d = format!("{a:?}");
                    wanted.iter().filter(|w| d.contains(w.as_str())).count()
                };
                // A ação que nomeia mais cartas desejadas; no empate, a primeira.
                let pick = actions
                    .iter()
                    .rev()
                    .max_by_key(|a| names(a))
                    .cloned()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
    let st = runner.state();
    let zombie = st
        .battlefield
        .iter()
        .filter_map(|id| st.objects.get(id))
        .find(|o| o.controller == P0 && o.name.contains("Zombie"))
        .map(|o| (o.power.unwrap_or_default(), o.toughness.unwrap_or_default()));
    (
        st.objects[&bear].zone,
        giant.map(|id| st.objects[&id].zone),
        st.objects[&ogre].zone,
        zombie,
    )
}

/// CR 701.17a + CR 608.2c: cada jogador mói três; Geralf exila o Gigante e o
/// Ogro (as criaturas postas em cemitérios) e cria um Zombie 7/7.
#[test]
fn stitcher_geralf_exiles_milled_creatures_for_a_zombie() {
    assert_eq!(
        stitcher_geralf(true),
        (
            Zone::Graveyard,
            Some(Zone::Exile),
            Zone::Exile,
            Some((7, 7))
        )
    );
}

/// Controle: sem o Gigante, as criaturas moídas são o Ogro e o Urso; a ficha
/// soma só o poder das cartas que de fato foram exiladas.
#[test]
fn stitcher_geralf_zombie_counts_only_the_exiled_power() {
    let (bear, _, ogre, zombie) = stitcher_geralf(false);
    assert_eq!(ogre, Zone::Exile);
    let expected = if bear == Zone::Exile { 5 } else { 3 };
    assert_eq!(zombie, Some((expected, expected)));
}

// ---------------------------------------------------------------------------
// Immortal Coil
// ---------------------------------------------------------------------------

const IMMORTAL_COIL: &str = "{T}, Exile two cards from your graveyard: Draw a card.\nIf damage would be dealt to you, prevent that damage. Exile a card from your graveyard for each 1 damage prevented this way.\nWhen there are no cards in your graveyard, you lose the game.";

/// P0 controla a Bobina com `graveyard` cards no cemitério e ativa um artefato
/// que causa `damage` de dano a si mesmo (uma habilidade, para que nenhum card
/// novo chegue ao cemitério). Devolve a vida de P0, quantos cards sobram no
/// cemitério, quantos dele foram exilados e se P0 perdeu o jogo.
fn immortal_coil(graveyard: usize, damage: u32) -> (i32, usize, usize, bool) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_artifact_from_oracle(P0, "Immortal Coil", IMMORTAL_COIL);
    for i in 0..graveyard {
        s.add_artifact_to_graveyard(P0, &format!("Sucata {i}"));
    }
    let cannon = s
        .add_artifact_from_oracle(
            P0,
            "Canhão",
            &format!("{{T}}: Canhão deals {damage} damage to target player."),
        )
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: cannon,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa o Canhão");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P0)),
                    })
                    .expect("mira P0");
            }
            WaitingFor::EffectZoneChoice { cards, count, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: cards.into_iter().take(count).collect(),
                    })
                    .expect("escolhe os cards a exilar");
            }
            WaitingFor::GameOver { .. } => break,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    let st = runner.state();
    let exiled = st
        .exile
        .iter()
        .filter(|id| st.objects[id].owner == P0)
        .count();
    (
        st.players[0].life,
        st.players[0].graveyard.len(),
        exiled,
        st.players[0].is_eliminated || matches!(st.waiting_for, WaitingFor::GameOver { .. }),
    )
}

/// CR 615.5 + CR 107.1: os 3 de dano são prevenidos e saem 3 cards do
/// cemitério para o exílio; sobram 2 e P0 segue no jogo.
#[test]
fn immortal_coil_exiles_one_graveyard_card_per_prevented_damage() {
    assert_eq!(immortal_coil(5, 3), (20, 2, 3, false));
}

/// Controle: com só 2 cards para 3 de dano, o dano inteiro é prevenido mesmo
/// assim (CR 609.3: exila o que existe), o cemitério esvazia e o gatilho de
/// estado faz P0 perder o jogo (CR 104.3e).
#[test]
fn immortal_coil_empty_graveyard_loses_the_game() {
    assert_eq!(immortal_coil(2, 3), (20, 0, 2, true));
}

// ---------------------------------------------------------------------------
// Lily Bowen, Raging Grandma
// ---------------------------------------------------------------------------

const LILY_BOWEN: &str = "Vigilance\nLily Bowen enters with two +1/+1 counters on it.\nAt the beginning of your upkeep, double the number of +1/+1 counters on Lily Bowen if its power is 16 or less. Otherwise, remove all but one +1/+1 counter from it, then you gain 1 life for each +1/+1 counter removed this way.";

/// Lily (0/0) começa com `counters` marcadores +1/+1 e o gatilho da manutenção
/// de P0 resolve. Devolve os marcadores dela e a vida de P0.
fn lily_bowen(counters: u32) -> (u32, i32) {
    use engine::game::triggers::process_triggers;
    use engine::types::events::GameEvent;
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::Upkeep);
    let lily = s
        .add_creature_from_oracle(P0, "Lily Bowen, Raging Grandma", 0, 0, LILY_BOWEN)
        .with_plus_counters(counters)
        .id();
    let mut runner = s.build();
    runner.state_mut().active_player = P0;
    engine::game::layers::evaluate_layers(runner.state_mut());
    process_triggers(
        runner.state_mut(),
        &[GameEvent::PhaseChanged {
            phase: Phase::Upkeep,
        }],
    );
    runner.advance_until_stack_empty();
    (
        runner.state().objects[&lily]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        runner.state().players[0].life,
    )
}

/// CR 122.1 + CR 107.1b: com poder 17 ela fica com um marcador e P0 ganha 1
/// de vida por cada um dos 16 removidos.
#[test]
fn lily_bowen_keeps_one_counter_and_gains_life_for_the_rest() {
    assert_eq!(lily_bowen(17), (1, 36));
}

/// Controle: com poder 2 os marcadores dobram e ninguém ganha vida.
#[test]
fn lily_bowen_at_low_power_doubles_instead() {
    assert_eq!(lily_bowen(2), (4, 20));
}

// ---------------------------------------------------------------------------
// Sekki, Seasons' Guide
// ---------------------------------------------------------------------------

const SEKKI: &str = "Sekki enters with eight +1/+1 counters on it.\nIf damage would be dealt to Sekki, prevent that damage, remove that many +1/+1 counters from Sekki, and create that many 1/1 colorless Spirit creature tokens.\nSacrifice eight Spirits: Return this card from your graveyard to the battlefield.";

/// Sekki (0/0) tem `counters` marcadores +1/+1 e P0 lhe causa `damage` de dano
/// com uma mágica. Devolve os marcadores que sobram, o dano marcado e quantas
/// fichas Spirit P0 tem.
fn sekki(counters: u32, damage: u32) -> (u32, u32, usize) {
    use engine::types::ability::TargetRef;
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let sekki = s
        .add_creature_from_oracle(P0, "Sekki, Seasons' Guide", 0, 0, SEKKI)
        .id();
    s.with_counter(sekki, CounterType::Plus1Plus1, counters);
    let bolt = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Raio",
            true,
            &format!("Raio deals {damage} damage to target creature."),
        )
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, bolt), "conjura o Raio");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(sekki)),
                    })
                    .expect("mira Sekki");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    let st = runner.state();
    let obj = &st.objects[&sekki];
    let spirits = st
        .battlefield
        .iter()
        .filter_map(|id| st.objects.get(id))
        .filter(|o| o.controller == P0 && o.name.contains("Spirit"))
        .count();
    (
        obj.counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        obj.damage_marked,
        spirits,
    )
}

/// CR 615.5: 3 de dano é prevenido, saem 3 marcadores e P0 cria 3 Spirits.
#[test]
fn sekki_turns_prevented_damage_into_spirits() {
    assert_eq!(sekki(8, 3), (5, 0, 3));
}

/// Controle (ruling de Sekki): com 2 marcadores e 3 de dano, saem os 2 e ainda
/// são criadas 3 fichas, pelo dano prevenido; Sekki vira 0/0 e não fica com
/// dano marcado.
#[test]
fn sekki_creates_tokens_for_the_damage_not_the_counters() {
    assert_eq!(sekki(2, 3).1, 0);
    assert_eq!(sekki(2, 3).2, 3);
}

// ---------------------------------------------------------------------------
// Kaya, Spirits' Justice
// ---------------------------------------------------------------------------

const KAYA_SPIRITS_JUSTICE: &str = "Whenever one or more creatures you control and/or creature cards in your graveyard are put into exile, you may choose a creature card from among them. Until end of turn, target token you control becomes a copy of it, except it has flying.\n[+2]: Surveil 2, then exile a card from a graveyard.\n[+1]: Create a 1/1 white and black Spirit creature token with flying.\n[−2]: Exile target creature you control. For each other player, exile up to one target creature that player controls.";

/// P0 ativa o −2 de Kaya com dois Ursos seus e dois de P1, escolhendo os alvos
/// de `picks` na ordem em que forem legais (o resto é recusado). Devolve as
/// zonas de [meu Urso 1, meu Urso 2, Urso de P1 1, Urso de P1 2] e se algum
/// pedido de alvo ofereceu ao mesmo tempo o meu Urso 2 e um Urso de P1.
fn kaya_minus_two(pick_theirs: bool) -> (Vec<Zone>, bool) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let kaya = s
        .add_planeswalker_from_oracle(
            P0,
            "Kaya, Spirits' Justice",
            "Kaya",
            5,
            KAYA_SPIRITS_JUSTICE,
        )
        .id();
    let mine = s.add_creature(P0, "Urso A", 2, 2).id();
    let mine2 = s.add_creature(P0, "Urso B", 2, 2).id();
    let theirs = s.add_creature(P1, "Urso C", 2, 2).id();
    let theirs2 = s.add_creature(P1, "Urso D", 2, 2).id();
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: kaya,
            ability_index: 2,
            payment_mode: Default::default(),
        })
        .expect("ativa o −2");
    let picks: Vec<ObjectId> = if pick_theirs {
        vec![mine, theirs]
    } else {
        vec![mine]
    };
    let mut chosen = Vec::new();
    let mut mixed = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { selection, .. } => {
                let legal = &selection.current_legal_targets;
                if legal.contains(&TargetRef::Object(mine2))
                    && legal.contains(&TargetRef::Object(theirs))
                {
                    mixed = true;
                }
                // CR 115.1c: o −2 anuncia, para cada outro jogador, o jogador e
                // depois até uma criatura dele.
                let target = if legal.contains(&TargetRef::Player(P1)) {
                    Some(TargetRef::Player(P1))
                } else {
                    let pick = picks
                        .iter()
                        .find(|id| {
                            !chosen.contains(*id) && legal.contains(&TargetRef::Object(**id))
                        })
                        .copied();
                    if let Some(id) = pick {
                        chosen.push(id);
                    }
                    pick.map(TargetRef::Object)
                };
                runner
                    .act(GameAction::ChooseTarget { target })
                    .expect("escolhe alvo");
            }
            // O gatilho da própria Kaya ("you may choose a creature card from
            // among them") não tem ficha para virar cópia: recusa.
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: false })
                    .expect("recusa o gatilho");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    let st = runner.state();
    (
        [mine, mine2, theirs, theirs2]
            .iter()
            .map(|id| st.objects[id].zone)
            .collect(),
        mixed,
    )
}

/// CR 102.3 + CR 115.1: o −2 exila o Urso escolhido de P0 e, pelo outro
/// jogador, um Urso de P1; os outros dois ficam.
#[test]
fn kaya_exiles_one_creature_for_each_other_player() {
    assert_eq!(
        kaya_minus_two(true),
        (
            vec![
                Zone::Exile,
                Zone::Battlefield,
                Zone::Exile,
                Zone::Battlefield
            ],
            false
        )
    );
}

/// Controle: recusando o alvo do outro jogador ("up to one"), só o Urso de P0
/// sai; e nenhum pedido mistura criatura de P0 com a de P1.
#[test]
fn kaya_other_player_slot_is_optional() {
    assert_eq!(
        kaya_minus_two(false),
        (
            vec![
                Zone::Exile,
                Zone::Battlefield,
                Zone::Battlefield,
                Zone::Battlefield
            ],
            false
        )
    );
}

// Mikey & Don, Party Planners (verbatim Oracle text):
// "Ward {2}
// You may look at the top card of your library any time.
// You may play lands and cast Mutant, Ninja, or Turtle spells from the top of
// your library. If you cast a creature spell this way, that creature enters
// with an additional +1/+1 counter on it."
//
// CR 614.1c + CR 122.6: the "enters with" rider gives the permanent the counter
// as it enters. CR 608.2c: the "creature spell" gate is checked against the
// spell cast this way; CR 400.7h: a spell cast from hand isn't cast "this way".
const MIKEY_AND_DON: &str = "Ward {2}\nYou may look at the top card of your library any time.\nYou may play lands and cast Mutant, Ninja, or Turtle spells from the top of your library. If you cast a creature spell this way, that creature enters with an additional +1/+1 counter on it.";

enum MikeySpell {
    TurtleCreatureFromTop,
    TurtleCreatureFromHand,
    TurtleArtifactFromTop,
}

/// Casts a {1}{G} Turtle from where `spell` puts it with Mikey & Don on P0's
/// battlefield; returns the +1/+1 counters on the permanent it becomes.
fn mikey_and_don_counters(spell: MikeySpell) -> u32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Mikey & Don, Party Planners", 3, 3, MIKEY_AND_DON);
    let cost = ManaCost::Cost {
        shards: vec![engine::types::mana::ManaCostShard::Green],
        generic: 1,
    };
    let turtle = match spell {
        MikeySpell::TurtleCreatureFromTop => scenario
            .add_creature_to_library_top(P0, "Snapping Turtle", 2, 2)
            .with_subtypes(vec!["Turtle"])
            .with_mana_cost(cost)
            .id(),
        MikeySpell::TurtleCreatureFromHand => scenario
            .add_creature_to_hand(P0, "Snapping Turtle", 2, 2)
            .with_subtypes(vec!["Turtle"])
            .with_mana_cost(cost)
            .id(),
        MikeySpell::TurtleArtifactFromTop => scenario
            .add_creature_to_library_top(P0, "Turtle Shell", 0, 0)
            .as_artifact()
            .with_subtypes(vec!["Turtle"])
            .with_mana_cost(cost)
            .id(),
    };
    scenario.with_mana_pool(
        P0,
        (0..2)
            .map(|_| ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    let outcome = runner.cast(turtle).resolve();
    assert_eq!(
        outcome.zone_of(turtle),
        Zone::Battlefield,
        "the Turtle spell resolves onto the battlefield"
    );
    assert!(runner.state().stack.is_empty());
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
    runner.state().objects[&turtle]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn mikey_and_don_creature_cast_from_top_enters_with_a_counter() {
    assert_eq!(mikey_and_don_counters(MikeySpell::TurtleCreatureFromTop), 1);
}

#[test]
fn mikey_and_don_creature_cast_from_hand_gets_no_counter() {
    assert_eq!(
        mikey_and_don_counters(MikeySpell::TurtleCreatureFromHand),
        0
    );
}

#[test]
fn mikey_and_don_noncreature_turtle_cast_from_top_gets_no_counter() {
    assert_eq!(mikey_and_don_counters(MikeySpell::TurtleArtifactFromTop), 0);
}

// Elspeth Conquers Death (verbatim Oracle text, reminder text omitted):
// "I — Exile target permanent an opponent controls with mana value 3 or greater.
// II — Noncreature spells your opponents cast cost {2} more to cast until your
// next turn.
// III — Return target creature or planeswalker card from your graveyard to the
// battlefield. Put a +1/+1 counter or a loyalty counter on it."
//
// CR 714.3c: the precombat-main lore counter triggers the next chapter
// (CR 714.2b). CR 601.2f: chapter II raises the total cost of the opponents'
// noncreature spells; CR 611.2a: the effect lasts as long as it states, so
// "until your next turn" ends as that turn begins.
const ELSPETH_CONQUERS_DEATH: &str = "I — Exile target permanent an opponent controls with mana value 3 or greater.\nII — Noncreature spells your opponents cast cost {2} more to cast until your next turn.\nIII — Return target creature or planeswalker card from your graveyard to the battlefield. Put a +1/+1 counter or a loyalty counter on it.";

/// Elspeth Conquers Death on P0's battlefield with `lore` counters, parked at
/// the end of P0's previous turn so the next precombat main adds a counter.
fn elspeth_saga(scenario: &mut GameScenario, lore: u32) -> ObjectId {
    let saga = scenario
        .add_creature(P0, "Elspeth Conquers Death", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                engine::types::mana::ManaCostShard::White,
                engine::types::mana::ManaCostShard::White,
            ],
            generic: 3,
        })
        .from_oracle_text(ELSPETH_CONQUERS_DEATH)
        .id();
    if lore > 0 {
        scenario.with_counter(saga, engine::types::counter::CounterType::Lore, lore);
    }
    scenario.with_library_top(P0, &["Plains", "Plains", "Plains"]);
    scenario.with_library_top(P1, &["Forest", "Forest", "Forest"]);
    saga
}

fn park_at_end_of_p0_turn(runner: &mut GameRunner) {
    let state = runner.state_mut();
    state.turn_number = 1;
    state.active_player = P0;
    state.phase = Phase::End;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
}

/// From the parked end of P0's turn, walk P1's turn and stop in P0's next
/// precombat main, after its lore counter (CR 714.3c).
fn walk_to_next_p0_precombat_main(runner: &mut GameRunner) {
    park_at_end_of_p0_turn(runner);
    for _ in 0..128 {
        let state = runner.state();
        if state.active_player == P0 && state.phase == Phase::PreCombatMain && state.turn_number > 1
        {
            return;
        }
        match state.waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                if runner.declare_attackers(&[]).is_err() {
                    runner.pass_both_players();
                }
            }
            WaitingFor::DeclareBlockers { .. } => {
                if runner.declare_blockers(&[]).is_err() {
                    runner.pass_both_players();
                }
            }
            _ => runner.pass_both_players(),
        }
    }
    panic!("never reached P0's next precombat main");
}

fn mana_cost(generic: u32) -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic,
    }
}

#[test]
fn elspeth_conquers_death_chapter_one_exiles_a_big_opponent_permanent() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let saga = elspeth_saga(&mut scenario, 0);
    let ogre = scenario
        .add_creature(P1, "Their Ogre", 3, 3)
        .with_mana_cost(mana_cost(3))
        .id();
    let bear = scenario
        .add_creature(P1, "Their Bear", 2, 2)
        .with_mana_cost(mana_cost(2))
        .id();
    let mine = scenario
        .add_creature(P0, "My Ogre", 3, 3)
        .with_mana_cost(mana_cost(3))
        .id();
    let golem = scenario
        .add_artifact_from_oracle(P1, "Their Golem Statue", "")
        .with_mana_cost(mana_cost(4))
        .id();
    let mut runner = scenario.build();
    walk_to_next_p0_precombat_main(&mut runner);
    assert_eq!(
        runner.state().objects[&saga]
            .counters
            .get(&engine::types::counter::CounterType::Lore)
            .copied(),
        Some(1)
    );
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::TriggerTargetSelection { .. }
        ),
        "chapter I asks for its target, got {:?}",
        runner.state().waiting_for
    );
    for illegal in [bear, mine] {
        assert!(
            runner
                .act(GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(illegal)),
                })
                .is_err(),
            "mana value 2 and P0's own permanent aren't legal targets"
        );
    }
    runner
        .act(GameAction::ChooseTarget {
            target: Some(engine::types::ability::TargetRef::Object(ogre)),
        })
        .expect("the opponent's mana value 3 creature is a legal target");
    runner.pass_both_players();
    assert_eq!(runner.state().objects[&ogre].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&golem].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&mine].zone, Zone::Battlefield);
}

#[test]
fn elspeth_conquers_death_chapter_two_tax_lasts_until_your_next_turn() {
    use engine::game::casting::display_spell_cost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let saga = elspeth_saga(&mut scenario, 1);
    let their_instant = scenario
        .add_spell_to_hand_from_oracle(P1, "Their Instant", true, "Draw a card.")
        .with_mana_cost(mana_cost(1))
        .id();
    let their_creature = scenario
        .add_creature_to_hand_from_oracle(P1, "Their Bear", 2, 2, "")
        .with_mana_cost(mana_cost(1))
        .id();
    let mut runner = scenario.build();
    let generic = |runner: &GameRunner, id| match display_spell_cost(runner.state(), P1, id) {
        Some(ManaCost::Cost { generic, .. }) => generic,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        generic(&runner, their_instant),
        1,
        "no tax before chapter II"
    );

    walk_to_next_p0_precombat_main(&mut runner);
    assert_eq!(
        runner.state().objects[&saga]
            .counters
            .get(&engine::types::counter::CounterType::Lore)
            .copied(),
        Some(2)
    );
    runner.pass_both_players();
    assert!(runner.state().stack.is_empty(), "chapter II resolved");
    assert_eq!(generic(&runner, their_instant), 3, "{{2}} more this turn");
    assert_eq!(
        generic(&runner, their_creature),
        1,
        "creature spells untouched"
    );

    // P1's turn: the tax still applies.
    runner.advance_to_phase(Phase::End);
    runner.pass_both_players();
    runner.advance_to_phase(Phase::PreCombatMain);
    assert_eq!(runner.state().active_player, P1);
    assert_eq!(
        generic(&runner, their_instant),
        3,
        "the tax lasts through the opponent's turn"
    );

    // CR 611.2a: it ends as P0's next turn begins.
    runner.advance_to_phase(Phase::End);
    runner.pass_both_players();
    runner.advance_to_phase(Phase::Upkeep);
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(generic(&runner, their_instant), 1, "the tax is gone");
}

// Gibbering Descent (verbatim Oracle text, reminder text omitted):
// "At the beginning of each player's upkeep, that player loses 1 life and
// discards a card.
// Hellbent — Skip your upkeep step if you have no cards in hand.
// Madness {2}{B}{B}"
//
// CR 614.1b + CR 614.10: "skip" replaces the step with nothing, so nothing
// scheduled for it happens (CR 614.10a), the upkeep trigger included. The
// hellbent gate is checked as the step would begin.
const GIBBERING_DESCENT: &str = "At the beginning of each player's upkeep, that player loses 1 life and discards a card.\nHellbent — Skip your upkeep step if you have no cards in hand.\nMadness {2}{B}{B}";

/// Gibbering Descent on P0's battlefield; P0 holds `hand` cards. Walks from
/// the end of P1's turn into P0's draw step, answering any prompt with the
/// first legal action. Returns (P0's life lost, cards P0 discarded).
fn gibbering_descent_p0_upkeep(hand: usize) -> (i32, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Gibbering Descent", GIBBERING_DESCENT);
    let held: Vec<ObjectId> = (0..hand)
        .map(|i| scenario.add_card_to_hand(P0, &format!("Held Card {i}")))
        .collect();
    scenario.with_library_top(P0, &["Swamp", "Swamp", "Swamp"]);
    scenario.with_library_top(P1, &["Forest", "Forest", "Forest"]);
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.turn_number = 2;
        state.active_player = P1;
        state.phase = Phase::End;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    let life_before = runner.state().players[0].life;
    for _ in 0..64 {
        let state = runner.state();
        if state.active_player == P0 && state.phase == Phase::Draw {
            break;
        }
        if matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            runner.pass_both_players();
        } else {
            let action = engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("a prompt has a legal answer");
            runner
                .act(action)
                .expect("the first legal answer is accepted");
        }
    }
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(runner.state().phase, Phase::Draw);
    let discarded = held
        .iter()
        .filter(|id| runner.state().objects[id].zone == Zone::Graveyard)
        .count();
    (life_before - runner.state().players[0].life, discarded)
}

#[test]
fn gibbering_descent_hellbent_skips_your_upkeep_with_an_empty_hand() {
    assert_eq!(gibbering_descent_p0_upkeep(0), (0, 0));
}

#[test]
fn gibbering_descent_upkeep_trigger_drains_and_discards_with_cards_in_hand() {
    assert_eq!(gibbering_descent_p0_upkeep(1), (1, 1));
}

// ── Aeve, Progenitor Ooze ────────────────────────────────────────────────────

const AEVE: &str = "Storm (When you cast this spell, copy it for each spell cast before it this turn. Copies become tokens.)\nAeve isn't legendary if it's a token.\nAeve enters with a +1/+1 counter on it for each other Ooze you control.";

fn add_aeve(scenario: &mut GameScenario) -> ObjectId {
    scenario
        .add_creature_from_oracle(P0, "Aeve, Progenitor Ooze", 2, 2, AEVE)
        .as_legendary()
        .id()
}

fn is_legendary(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id]
        .card_types
        .supertypes
        .contains(&engine::types::card_type::Supertype::Legendary)
}

/// CR 205.4b + CR 613.1d: a token Aeve (a storm copy) loses the legendary
/// supertype, so CR 704.5j never asks its controller to choose between it and the
/// card Aeve.
#[test]
fn aeve_token_is_not_legendary_and_escapes_the_legend_rule() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let card = add_aeve(&mut scenario);
    let token = add_aeve(&mut scenario);
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;

    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(is_legendary(&runner, card), "the card Aeve stays legendary");
    assert!(
        !is_legendary(&runner, token),
        "the token Aeve isn't legendary"
    );

    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
    assert!(
        !matches!(runner.state().waiting_for, WaitingFor::ChooseLegend { .. }),
        "no legend-rule choice: {:?}",
        runner.state().waiting_for
    );
    assert_eq!(runner.state().objects[&card].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&token].zone, Zone::Battlefield);
}

/// CR 704.5j: control — two card Aeves are both legendary, so the legend rule
/// still applies to them.
#[test]
fn aeve_two_nontoken_copies_still_face_the_legend_rule() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let first = add_aeve(&mut scenario);
    let second = add_aeve(&mut scenario);
    let mut runner = scenario.build();

    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(is_legendary(&runner, first) && is_legendary(&runner, second));

    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::ChooseLegend { .. }),
        "two legendary Aeves must face the legend rule: {:?}",
        runner.state().waiting_for
    );
}

// ── Needle Drop ──────────────────────────────────────────────────────────────

const NEEDLE_DROP: &str =
    "Needle Drop deals 1 damage to any target that was dealt damage this turn.\nDraw a card.";
const SPARK: &str = "This spell deals 1 damage to any target.";

fn needle_drop_legal_targets(
    runner: &mut GameRunner,
    needle: ObjectId,
) -> Option<Vec<engine::types::ability::TargetRef>> {
    let card_id = runner.state().objects[&needle].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: needle,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .ok()?;
    match &runner.state().waiting_for {
        WaitingFor::TargetSelection { target_slots, .. } => {
            Some(target_slots[0].legal_targets.clone())
        }
        _ => None,
    }
}

/// CR 115.4 + CR 120.1: "any target that was dealt damage this turn" admits only
/// the player and the creature that were dealt damage this turn; the undamaged
/// player and creature aren't targets, and the spell then deals its damage and
/// draws.
#[test]
fn needle_drop_targets_only_what_was_dealt_damage_this_turn() {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"]);
    let hurt = scenario.add_creature(P1, "Hurt Bear", 3, 3).id();
    let fresh = scenario.add_creature(P1, "Fresh Bear", 3, 3).id();
    let spark_player = scenario
        .add_spell_to_hand_from_oracle(P0, "Spark", false, SPARK)
        .with_mana_cost(ManaCost::zero())
        .id();
    let spark_creature = scenario
        .add_spell_to_hand_from_oracle(P0, "Spark", false, SPARK)
        .with_mana_cost(ManaCost::zero())
        .id();
    let needle = scenario
        .add_spell_to_hand_from_oracle(P0, "Needle Drop", true, NEEDLE_DROP)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    runner.cast(spark_player).target_player(P1).resolve();
    runner.cast(spark_creature).target_object(hurt).resolve();

    let legal = needle_drop_legal_targets(&mut runner, needle).expect("target prompt");
    assert!(legal.contains(&TargetRef::Player(P1)), "{legal:?}");
    assert!(legal.contains(&TargetRef::Object(hurt)), "{legal:?}");
    assert!(!legal.contains(&TargetRef::Player(P0)), "{legal:?}");
    assert!(!legal.contains(&TargetRef::Object(fresh)), "{legal:?}");

    let library_before = runner.state().players[0].library.len();
    runner
        .act(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(hurt)),
        })
        .expect("choose the damaged creature");
    let mut events = Vec::new();
    for _ in 0..8 {
        if runner.state().objects[&needle].zone == Zone::Graveyard {
            break;
        }
        events.extend(
            runner
                .act(GameAction::PassPriority)
                .expect("resolve")
                .events,
        );
    }
    assert_eq!(
        runner.state().objects[&needle].zone,
        Zone::Graveyard,
        "Needle Drop resolved: {:?}",
        runner.state().waiting_for
    );
    assert_eq!(
        runner.state().objects[&hurt].damage_marked,
        2,
        "events: {events:?}"
    );
    assert_eq!(
        runner.state().players[0].library.len() + 1,
        library_before,
        "Needle Drop draws a card"
    );
}

/// CR 601.2c: control — with nothing dealt damage this turn there is no legal
/// target, so Needle Drop offers none.
#[test]
fn needle_drop_has_no_target_when_nothing_was_dealt_damage() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P1, "Fresh Bear", 3, 3);
    let needle = scenario
        .add_spell_to_hand_from_oracle(P0, "Needle Drop", true, NEEDLE_DROP)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    let legal = needle_drop_legal_targets(&mut runner, needle).unwrap_or_default();
    assert!(legal.is_empty(), "no legal target: {legal:?}");
    assert_eq!(runner.state().objects[&needle].zone, Zone::Hand);
}

// ---------------------------------------------------------------------------
// Widespread Brutality
// ---------------------------------------------------------------------------

const WIDESPREAD_BRUTALITY: &str = "Amass Zombies 2, then the Army you amassed deals damage equal to its power to each non-Army creature. (To amass Zombies 2, put two +1/+1 counters on an Army you control. It's also a Zombie. If you don't control an Army, create a 0/0 black Zombie Army creature token first.)";

fn add_brutality(scenario: &mut GameScenario) -> ObjectId {
    scenario
        .add_spell_to_hand_from_oracle(P0, "Widespread Brutality", false, WIDESPREAD_BRUTALITY)
        .with_mana_cost(ManaCost::zero())
        .id()
}

fn armies_of(runner: &GameRunner, player: PlayerId) -> Vec<ObjectId> {
    runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            runner.state().objects.get(id).is_some_and(|o| {
                o.controller == player && o.card_types.subtypes.iter().any(|s| s == "Army")
            })
        })
        .collect()
}

/// CR 701.47a + CR 701.47c + CR 120.1: with no Army, amass creates a 0/0 Zombie
/// Army that gets two +1/+1 counters; that Army then deals 2 damage to each
/// non-Army creature (both players' creatures), and takes none itself.
#[test]
fn widespread_brutality_new_army_deals_its_power_to_each_non_army_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let my_elf = scenario.add_creature(P0, "My Elf", 1, 1).id();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let ogre = scenario.add_creature(P1, "Ogre", 3, 3).id();
    let spell = add_brutality(&mut scenario);
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);

    let armies = armies_of(&runner, P0);
    assert_eq!(armies.len(), 1, "one Army token created");
    let army = &runner.state().objects[&armies[0]];
    assert_eq!(army.power, Some(2), "0/0 Army with two +1/+1 counters");
    assert_eq!(army.damage_marked, 0, "the Army is not a non-Army creature");
    assert_eq!(runner.state().objects[&bear].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&my_elf].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&ogre].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&ogre].damage_marked, 2);
}

/// CR 701.47a + CR 701.47c: control — an Army already on the battlefield gets the
/// counters and deals its own (larger) power; Armies, including an opponent's,
/// take no damage.
#[test]
fn widespread_brutality_existing_army_grows_and_spares_other_armies() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let army = scenario
        .add_creature(P0, "Old Army", 1, 1)
        .with_subtypes(vec!["Zombie", "Army"])
        .id();
    let their_army = scenario
        .add_creature(P1, "Their Army", 1, 1)
        .with_subtypes(vec!["Orc", "Army"])
        .id();
    let ogre = scenario.add_creature(P1, "Ogre", 3, 3).id();
    let wall = scenario.add_creature(P1, "Wall", 0, 4).id();
    let spell = add_brutality(&mut scenario);
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);

    assert_eq!(armies_of(&runner, P0), vec![army], "no new Army token");
    assert_eq!(runner.state().objects[&army].power, Some(3));
    assert_eq!(runner.state().objects[&army].damage_marked, 0);
    assert_eq!(runner.state().objects[&their_army].damage_marked, 0);
    assert_eq!(runner.state().objects[&ogre].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&wall].damage_marked, 3);
}

// ---------------------------------------------------------------------------
// Khorvath Brightflame (and the "your team controls" class)
// ---------------------------------------------------------------------------

const KHORVATH: &str = "Partner with Sylvia Brightspear (When this creature enters, target player may put Sylvia into their hand from their library, then shuffle.)\nFlying, haste\nKnights your team controls have flying and haste.";

fn has_kw(runner: &GameRunner, id: ObjectId, kw: engine::types::keywords::Keyword) -> bool {
    runner.state().objects[&id].keywords.contains(&kw)
}

/// CR 102.4 + CR 810.1: in Two-Headed Giant "your team" is you and your
/// teammate, so Khorvath gives flying and haste to its controller's Knights and
/// to the teammate's Knights, but not to the opposing team's.
#[test]
fn khorvath_grants_knights_on_your_team_in_two_headed_giant() {
    use engine::types::format::FormatConfig;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new_with_format(FormatConfig::two_headed_giant(), 4, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Khorvath Brightflame", 3, 4, KHORVATH);
    let my_knight = scenario
        .add_creature(P0, "My Knight", 2, 2)
        .with_subtypes(vec!["Human", "Knight"])
        .id();
    let mate_knight = scenario
        .add_creature(PlayerId(1), "Mate Knight", 2, 2)
        .with_subtypes(vec!["Human", "Knight"])
        .id();
    let foe_knight = scenario
        .add_creature(PlayerId(2), "Foe Knight", 2, 2)
        .with_subtypes(vec!["Human", "Knight"])
        .id();
    let my_bear = scenario.add_creature(P0, "My Bear", 2, 2).id();
    let mut runner = scenario.build();
    engine::game::layers::evaluate_layers(runner.state_mut());

    assert!(has_kw(&runner, my_knight, Keyword::Flying));
    assert!(has_kw(&runner, my_knight, Keyword::Haste));
    assert!(
        has_kw(&runner, mate_knight, Keyword::Flying),
        "teammate's Knight"
    );
    assert!(
        has_kw(&runner, mate_knight, Keyword::Haste),
        "teammate's Knight"
    );
    assert!(
        !has_kw(&runner, foe_knight, Keyword::Flying),
        "opposing team"
    );
    assert!(!has_kw(&runner, my_bear, Keyword::Flying), "not a Knight");
}

/// CR 102.4: control — outside a team game "your team" means "you": the
/// opponent's Knight gets nothing.
#[test]
fn khorvath_your_team_is_just_you_in_a_two_player_game() {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Khorvath Brightflame", 3, 4, KHORVATH);
    let my_knight = scenario
        .add_creature(P0, "My Knight", 2, 2)
        .with_subtypes(vec!["Human", "Knight"])
        .id();
    let their_knight = scenario
        .add_creature(P1, "Their Knight", 2, 2)
        .with_subtypes(vec!["Human", "Knight"])
        .id();
    let mut runner = scenario.build();
    engine::game::layers::evaluate_layers(runner.state_mut());

    assert!(has_kw(&runner, my_knight, Keyword::Flying));
    assert!(has_kw(&runner, my_knight, Keyword::Haste));
    assert!(!has_kw(&runner, their_knight, Keyword::Flying));
    assert!(!has_kw(&runner, their_knight, Keyword::Haste));
}

// ---------------------------------------------------------------------------
// Souls of the Faultless — "attacking player" como sujeito de perda de vida.
// ---------------------------------------------------------------------------

const SOULS_OF_THE_FAULTLESS: &str = "Defender\nWhenever this creature is dealt combat damage, you gain that much life and attacking player loses that much life.";

/// P1 ataca P0 com um 3/3; devolve (vida de P0, vida de P1) após o combate.
fn souls_of_the_faultless(block: bool) -> (i32, i32) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let souls = s
        .add_creature_from_oracle(P0, "Souls of the Faultless", 0, 4, SOULS_OF_THE_FAULTLESS)
        .id();
    let ogre = s.add_creature(P1, "Ogro", 3, 3).id();
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(ogre, AttackTarget::Player(P0))])
        .expect("ataca");
    for _ in 0..16 {
        let st = runner.state();
        if st.phase == Phase::EndCombat || st.phase == Phase::PostCombatMain {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                let blocks: Vec<(ObjectId, ObjectId)> =
                    if block { vec![(souls, ogre)] } else { vec![] };
                runner.declare_blockers(&blocks).expect("bloqueios");
            }
            _ => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
        }
    }
    (life(&runner, P0), life(&runner, P1))
}

/// CR 506.2 + CR 119.3: o jogador ativo é o jogador atacante; a Souls que
/// bloqueia e recebe 3 de dano de combate faz P0 ganhar 3 e P1 perder 3.
#[test]
fn souls_of_the_faultless_drains_the_attacking_player_when_blocking() {
    assert_eq!(souls_of_the_faultless(true), (23, 17));
}

/// Controle: sem bloqueio a Souls não recebe dano e nada dispara.
#[test]
fn souls_of_the_faultless_does_nothing_when_it_is_not_dealt_damage() {
    assert_eq!(souls_of_the_faultless(false), (17, 20));
}

// ---------------------------------------------------------------------------
// Ever-Watching Threshold — "if they attacked you and/or a planeswalker you
// control" depois de um cabeçalho de ataque de jogador.
// ---------------------------------------------------------------------------

const EVER_WATCHING_THRESHOLD: &str = "Whenever an opponent attacks, if they attacked you and/or a planeswalker you control, draw a card.";

/// Três jogadores; P1 ataca `defender` com dois 2/2. Devolve quantas cartas
/// P0 (o controlador do encantamento) comprou.
fn ever_watching_threshold(defender: PlayerId) -> usize {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Ever-Watching Threshold", EVER_WATCHING_THRESHOLD);
    s.add_card_to_library_top(P0, "Island");
    s.add_card_to_library_top(P0, "Island");
    let a = s.add_creature(P1, "Urso A", 2, 2).id();
    let b = s.add_creature(P1, "Urso B", 2, 2).id();
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    let before = hand_size(&runner, P0);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (a, AttackTarget::Player(defender)),
            (b, AttackTarget::Player(defender)),
        ])
        .expect("ataca");
    for _ in 0..6 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    hand_size(&runner, P0) - before
}

/// CR 508.3d + CR 603.4: um adversário ataca você com duas criaturas; o
/// gatilho é um só por declaração e compra uma carta.
#[test]
fn ever_watching_threshold_draws_once_when_an_opponent_attacks_you() {
    assert_eq!(ever_watching_threshold(P0), 1);
}

/// Controle: o adversário ataca outro jogador; a condição falha e nada é
/// comprado.
#[test]
fn ever_watching_threshold_ignores_attacks_on_another_player() {
    assert_eq!(ever_watching_threshold(PlayerId(2)), 0);
}

// ---------------------------------------------------------------------------
// Ian the Reckless — "if it's modified" e dano "to you and any target".
// ---------------------------------------------------------------------------

const IAN_THE_RECKLESS: &str = "Whenever Ian the Reckless attacks, if it's modified, you may have it deal damage equal to its power to you and any target. (Equipment, Auras you control, and counters are modifications.)";

/// Ian (2/1) ataca P1; com `modified`, tem um marcador +1/+1 (poder 3).
/// Aceita o gatilho mirando P1. Devolve (vida de P0, vida de P1) depois do
/// gatilho e antes do dano de combate.
fn ian_the_reckless(modified: bool) -> (i32, i32) {
    use engine::game::combat::AttackTarget;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let ian = s
        .add_creature_from_oracle(P0, "Ian the Reckless", 2, 1, IAN_THE_RECKLESS)
        .id();
    if modified {
        s.with_counter(ian, CounterType::Plus1Plus1, 1);
    }
    let mut runner = s.build();
    flush_layers(&mut runner);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(ian, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..12 {
        let st = runner.state();
        if st.phase != Phase::DeclareAttackers {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("aceita");
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Player(P1)),
                    })
                    .expect("mira P1");
            }
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    (life(&runner, P0), life(&runner, P1))
}

/// CR 700.9 + CR 120.1: modificado (poder 3), Ian causa 3 de dano a você e 3
/// ao alvo.
#[test]
fn ian_the_reckless_deals_its_power_to_you_and_any_target_when_modified() {
    assert_eq!(ian_the_reckless(true), (17, 17));
}

/// Controle: sem modificação a condição falha e ninguém sofre dano.
#[test]
fn ian_the_reckless_does_nothing_when_not_modified() {
    assert_eq!(ian_the_reckless(false), (20, 20));
}

// Savage Summoning (verbatim Oracle text):
// "This spell can't be countered.
// The next creature spell you cast this turn can be cast as though it had
// flash. That spell can't be countered. That creature enters with an additional
// +1/+1 counter on it."
//
// CR 601.2f + CR 608.2c: the three modifications apply to the same next creature
// spell. CR 614.1c + CR 122.6: the permanent it becomes enters with the counter.
const SAVAGE_SUMMONING: &str = "This spell can't be countered.\nThe next creature spell you cast this turn can be cast as though it had flash. That spell can't be countered. That creature enters with an additional +1/+1 counter on it.";

struct SummonedBear {
    /// The creature spell could be cast during the beginning of combat step.
    cast_at_instant_speed: bool,
    /// The creature spell on the stack had "can't be countered".
    uncounterable_on_stack: bool,
    /// +1/+1 counters on the permanent it became.
    counters: u32,
}

/// P0 is in its beginning of combat step, where a creature spell needs flash.
/// With `summon`, P0 first casts and resolves Savage Summoning; then P0 tries to
/// cast a 2/2 creature.
fn savage_summoning_bear(summon: bool) -> SummonedBear {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::BeginCombat);
    let summoning = scenario
        .add_spell_to_hand_from_oracle(P0, "Savage Summoning", true, SAVAGE_SUMMONING)
        .with_mana_cost(free())
        .id();
    let bear = scenario
        .add_creature_to_hand(P0, "Grizzly Bears", 2, 2)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    if summon {
        let outcome = runner.cast(summoning).resolve();
        assert_eq!(outcome.zone_of(summoning), Zone::Graveyard);
        assert_eq!(runner.state().phase, Phase::BeginCombat);
    }
    if !try_cast(&mut runner, bear) {
        return SummonedBear {
            cast_at_instant_speed: false,
            uncounterable_on_stack: false,
            counters: 0,
        };
    }
    assert_eq!(runner.state().objects[&bear].zone, Zone::Stack);
    let uncounterable_on_stack = runner.state().objects[&bear]
        .static_definitions
        .iter_all()
        .any(|sd| sd.mode == engine::types::statics::StaticMode::CantBeCountered);
    runner.resolve_top();
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
    SummonedBear {
        cast_at_instant_speed: true,
        uncounterable_on_stack,
        counters: runner.state().objects[&bear]
            .counters
            .get(&engine::types::counter::CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
    }
}

#[test]
fn savage_summoning_next_creature_has_flash_cant_be_countered_and_a_counter() {
    let bear = savage_summoning_bear(true);
    assert!(bear.cast_at_instant_speed, "the creature spell has flash");
    assert!(bear.uncounterable_on_stack, "that spell can't be countered");
    assert_eq!(
        bear.counters, 1,
        "that creature enters with a +1/+1 counter"
    );
}

#[test]
fn savage_summoning_absent_creature_cannot_be_cast_in_combat() {
    let bear = savage_summoning_bear(false);
    assert!(!bear.cast_at_instant_speed);
}

// Marcus, Mutant Mayor (verbatim Oracle text):
// "Vigilance, trample
// Whenever a creature you control deals combat damage to a player, draw a card
// if that creature has a +1/+1 counter on it. If it doesn't, put a +1/+1
// counter on it."
//
// CR 608.2c: the counter check reads the creature as the instruction resolves,
// and "If it doesn't" is the else branch of that check. CR 122.1: +1/+1
// counters.
const MARCUS_MUTANT_MAYOR: &str = "Vigilance, trample\nWhenever a creature you control deals combat damage to a player, draw a card if that creature has a +1/+1 counter on it. If it doesn't, put a +1/+1 counter on it.";

/// P0 controls Marcus and a 2/2 with `counters` +1/+1 counters and attacks P1
/// with the 2/2, unblocked. Returns (cards P0 drew, +1/+1 counters on the 2/2
/// after combat).
fn marcus_combat(counters: u32) -> (usize, u32) {
    use engine::game::combat::AttackTarget;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Marcus, Mutant Mayor", 4, 4, MARCUS_MUTANT_MAYOR);
    let mutant = s.add_creature(P0, "Mutante", 2, 2).id();
    s.with_counter(mutant, CounterType::Plus1Plus1, counters);
    for _ in 0..3 {
        s.add_card_to_library_top(P0, "Ilha");
    }
    let mut runner = s.build();
    let hand_before = hand_size(&runner, P0);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(mutant, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..16 {
        let st = runner.state();
        if st.phase == Phase::EndCombat || st.phase == Phase::PostCombatMain {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueio");
            }
            _ => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
        }
    }
    let after = runner.state().objects[&mutant]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (hand_size(&runner, P0) - hand_before, after)
}

/// CR 608.2c: a creature with a +1/+1 counter that deals combat damage draws a
/// card and gets no new counter.
#[test]
fn marcus_draws_when_the_creature_has_a_counter() {
    assert_eq!(marcus_combat(1), (1, 1));
}

/// Control: without a counter, the creature gets one and nothing is drawn.
#[test]
fn marcus_puts_a_counter_when_the_creature_has_none() {
    assert_eq!(marcus_combat(0), (0, 1));
}

// ---------------------------------------------------------------------------
// Mishra's Domination — "As long as you control enchanted creature, it gets
// +2/+2. Otherwise, it can't block."
// ---------------------------------------------------------------------------

const MISHRAS_DOMINATION: &str =
    "Enchant creature\nAs long as you control enchanted creature, it gets +2/+2. Otherwise, it can't block.";

/// A aura, controlada por `aura_controller`, encanta um Urso 2/2 de P1. P0
/// ataca com um 2/2 e P1 tenta bloquear com o Urso. Devolve o poder do Urso e
/// se o bloqueio foi aceito.
fn mishras_domination(aura_controller: PlayerId) -> (i32, bool) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_enchantment_from_oracle(aura_controller, "Mishra's Domination", MISHRAS_DOMINATION)
        .with_subtypes(vec!["Aura"])
        .id();
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    let attacker = s.add_creature(P0, "Atacante", 2, 2).id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), aura, bear);
    flush_layers(&mut runner);
    let power = runner.state().objects[&bear].power.unwrap_or(0);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
        }
    }
    let blocked = runner.declare_blockers(&[(bear, attacker)]).is_ok();
    (power, blocked)
}

/// CR 303.4e + CR 611.3a: quem controla a aura controla a criatura, então ela
/// ganha +2/+2 e bloqueia normalmente.
#[test]
fn mishras_domination_pumps_a_creature_its_controller_controls() {
    assert_eq!(mishras_domination(P1), (4, true));
}

/// CR 509.1b: na criatura de outro jogador, não há bônus e ela não pode
/// bloquear.
#[test]
fn mishras_domination_on_an_opponents_creature_stops_it_blocking() {
    assert_eq!(mishras_domination(P0), (2, false));
}

// ---------------------------------------------------------------------------
// Dog Umbra — "As long as another player controls enchanted creature, it
// can't attack or block. Otherwise, this Aura has umbra armor."
// ---------------------------------------------------------------------------

const DOG_UMBRA: &str = "Flash\nEnchant creature\nAs long as another player controls enchanted creature, it can't attack or block. Otherwise, this Aura has umbra armor. (If enchanted creature would be destroyed, instead remove all damage from it and destroy this Aura.)";

const MURDER: &str = "Destroy target creature.";

/// Dog Umbra de P0 encanta um Urso de `host_controller`; P0 conjura "Destroy
/// target creature" no Urso. Devolve as zonas finais do Urso e da aura.
fn dog_umbra_destroy(host_controller: PlayerId) -> (Zone, Zone) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_enchantment_from_oracle(P0, "Dog Umbra", DOG_UMBRA)
        .with_subtypes(vec!["Aura"])
        .id();
    let bear = s.add_creature(host_controller, "Urso", 2, 2).id();
    let murder = s
        .add_spell_to_hand_from_oracle(P0, "Assassinato", true, MURDER)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), aura, bear);
    flush_layers(&mut runner);
    assert!(try_cast(&mut runner, murder), "conjura a remoção");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(bear)),
            },
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (st.objects[&bear].zone, st.objects[&aura].zone)
}

/// CR 702.89a: na criatura do próprio controlador, a aura tem umbra armor: o
/// Urso fica e a aura vai para o cemitério.
#[test]
fn dog_umbra_has_umbra_armor_on_its_controllers_creature() {
    assert_eq!(dog_umbra_destroy(P0), (Zone::Battlefield, Zone::Graveyard));
}

/// Controle: na criatura de outro jogador não há umbra armor, e o Urso morre.
#[test]
fn dog_umbra_without_umbra_armor_on_an_opponents_creature() {
    assert_eq!(dog_umbra_destroy(P1).0, Zone::Graveyard);
}

/// CR 508.1c + CR 509.1b: na criatura de outro jogador, ela não pode bloquear.
#[test]
fn dog_umbra_stops_an_opponents_creature_from_blocking() {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_enchantment_from_oracle(P0, "Dog Umbra", DOG_UMBRA)
        .with_subtypes(vec!["Aura"])
        .id();
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    let attacker = s.add_creature(P0, "Atacante", 2, 2).id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), aura, bear);
    flush_layers(&mut runner);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
        }
    }
    assert!(runner.declare_blockers(&[(bear, attacker)]).is_err());
}

// ---------------------------------------------------------------------------
// Outmuscle — "Put a +1/+1 counter on target creature you control, then it
// fights target creature you don't control. Adamant — If at least three green
// mana was spent to cast this spell, the creature you control gains
// indestructible until end of turn."
// ---------------------------------------------------------------------------

const OUTMUSCLE: &str = "Put a +1/+1 counter on target creature you control, then it fights target creature you don't control. (Each deals damage equal to its power to the other.)\nAdamant — If at least three green mana was spent to cast this spell, the creature you control gains indestructible until end of turn.";

/// P0 conjura Outmuscle ({3}{G}) pagando com `mana`: o Urso 2/2 dele ganha um
/// marcador e luta com o Ogro 5/5 de P1. Devolve as zonas do Urso e do Ogro e
/// o dano marcado no Ogro.
fn outmuscle(mana: &[ManaType]) -> (Zone, Zone, u32) {
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let ogre = s.add_creature(P1, "Ogro", 5, 5).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Outmuscle", false, OUTMUSCLE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 3,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, mana);
    assert!(try_cast(&mut runner, spell), "conjura Outmuscle");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { selection, .. } => {
                let legal = &selection.current_legal_targets;
                let pick = [bear, ogre]
                    .into_iter()
                    .map(TargetRef::Object)
                    .find(|t| legal.contains(t));
                GameAction::ChooseTarget { target: pick }
            }
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (
        st.objects[&bear].zone,
        st.objects[&ogre].zone,
        st.objects[&ogre].damage_marked,
    )
}

/// CR 207.2c (palavra de habilidade adamant) + CR 701.14a: com três verdes gastos, a criatura sua
/// ganha indestrutível, sobrevive à luta e causa 3 no Ogro.
#[test]
fn outmuscle_adamant_keeps_your_creature_alive_through_the_fight() {
    assert_eq!(
        outmuscle(&[ManaType::Green; 4]),
        (Zone::Battlefield, Zone::Battlefield, 3)
    );
}

/// Controle: sem três verdes, o Urso 3/3 morre para o Ogro 5/5.
#[test]
fn outmuscle_without_adamant_your_creature_dies_in_the_fight() {
    assert_eq!(
        outmuscle(&[
            ManaType::Green,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless
        ])
        .0,
        Zone::Graveyard
    );
}

// ---------------------------------------------------------------------------
// Nature's Chosen — "Tap enchanted creature: Untap target artifact, creature,
// or land. Activate only if enchanted creature is white and untapped and only
// once each turn."
// ---------------------------------------------------------------------------

const NATURES_CHOSEN: &str = "Enchant creature you control\n{0}: Untap enchanted creature. Activate only during your turn and only once each turn.\nTap enchanted creature: Untap target artifact, creature, or land. Activate only if enchanted creature is white and untapped and only once each turn.";

/// A aura encanta uma criatura de P0 (branca se `white`); P0 tenta ativar a
/// segunda habilidade para desvirar o próprio terreno virado. Devolve se a
/// ativação foi aceita e se o terreno terminou desvirado.
fn natures_chosen(white: bool) -> (bool, bool) {
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let aura = s
        .add_enchantment_from_oracle(P0, "Nature's Chosen", NATURES_CHOSEN)
        .with_subtypes(vec!["Aura"])
        .id();
    let color = if white {
        ManaColor::White
    } else {
        ManaColor::Green
    };
    let host = s
        .add_creature(P0, "Escudeiro", 2, 2)
        .with_color(vec![color])
        .id();
    let land = s.add_land(P0, "Floresta").id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
    runner.state_mut().objects.get_mut(&land).unwrap().tapped = true;
    flush_layers(&mut runner);
    let activated = runner
        .act(GameAction::ActivateAbility {
            source_id: aura,
            ability_index: 1,
            payment_mode: Default::default(),
        })
        .is_ok();
    if activated {
        for _ in 0..30 {
            let st = runner.state();
            if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
                break;
            }
            let action = match &st.waiting_for {
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(land)),
                },
                _ => engine::ai_support::legal_actions(st)
                    .into_iter()
                    .next()
                    .expect("ação"),
            };
            runner.act(action).expect("ação aceita");
        }
    }
    (activated, !runner.state().objects[&land].tapped)
}

/// CR 602.1b: com a criatura encantada branca e desvirada, a habilidade é
/// ativada e desvira o terreno.
#[test]
fn natures_chosen_untaps_a_land_when_the_creature_is_white_and_untapped() {
    assert_eq!(natures_chosen(true), (true, true));
}

/// CR 602.1b + CR 602.5: com a criatura não branca, a restrição impede a ativação.
#[test]
fn natures_chosen_cannot_activate_on_a_nonwhite_creature() {
    assert_eq!(natures_chosen(false), (false, false));
}

const JASON_BRIGHT: &str = "Whenever a Zombie or Mutant you control dies, if its power was different from its base power, draw a card.\nCome Fly With Me — {2}, Sacrifice a creature: Put a +1/+1 counter on target creature you control. It gains flying until end of turn.";

/// Jason Bright, Glowing Prophet: um Zumbi do controlador morre; devolve
/// quantos cards o controlador comprou.
fn jason_bright_draws(counters: u32) -> usize {
    use engine::types::ability::TargetRef;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Jason Bright, Glowing Prophet", 2, 3, JASON_BRIGHT)
        .with_subtypes(vec!["Zombie", "Mutant", "Advisor"]);
    let zombie = s
        .add_creature(P0, "Zumbi", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    if counters > 0 {
        s.with_counter(zombie, CounterType::Plus1Plus1, counters);
    }
    s.add_card_to_library_top(P0, "Card A");
    s.add_card_to_library_top(P0, "Card B");
    let murder = s
        .add_spell_to_hand_from_oracle(P0, "Assassinato", true, MURDER)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    flush_layers(&mut runner);
    assert!(try_cast(&mut runner, murder), "conjura a remoção");
    let library_before = runner.state().players[0].library.len();
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(zombie)),
            },
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    assert_eq!(st.objects[&zombie].zone, Zone::Graveyard, "o Zumbi morreu");
    library_before - st.players[0].library.len()
}

/// CR 603.10a + CR 613.4b: o Zumbi morreu com um marcador +1/+1, então o poder
/// dele (3) era diferente do poder base (2): compra um card.
#[test]
fn jason_bright_draws_when_the_dying_zombie_had_modified_power() {
    assert_eq!(jason_bright_draws(1), 1);
}

/// Controle (CR 603.4): sem marcador, poder igual ao base, não compra nada.
#[test]
fn jason_bright_does_not_draw_when_the_dying_zombie_had_base_power() {
    assert_eq!(jason_bright_draws(0), 0);
}

const FACE_OF_DIVINITY: &str = "Enchant creature\nEnchanted creature gets +2/+2.\nAs long as another Aura is attached to enchanted creature, it has first strike and lifelink.";

/// Face of Divinity num Urso 2/2, com ou sem outra Aura também presa nele.
/// Devolve (poder, tem iniciativa, tem vínculo com a vida).
fn face_of_divinity(another_aura: bool) -> (i32, bool, bool) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let face = s
        .add_enchantment_from_oracle(P0, "Face of Divinity", FACE_OF_DIVINITY)
        .with_subtypes(vec!["Aura"])
        .id();
    let other = s
        .add_enchantment_from_oracle(P0, "Outra Aura", "Enchant creature")
        .with_subtypes(vec!["Aura"])
        .id();
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), face, bear);
    if another_aura {
        engine::game::effects::attach::attach_to(runner.state_mut(), other, bear);
    }
    flush_layers(&mut runner);
    let st = runner.state();
    let b = &st.objects[&bear];
    let f = &st.objects[&face];
    assert!(
        !f.has_keyword(&Keyword::FirstStrike),
        "a própria Aura não ganha nada"
    );
    (
        b.power.unwrap_or(0),
        b.has_keyword(&Keyword::FirstStrike),
        b.has_keyword(&Keyword::Lifelink),
    )
}

/// CR 303.4 + CR 611.3a: com outra Aura presa à criatura, ela tem +2/+2,
/// iniciativa e vínculo com a vida.
#[test]
fn face_of_divinity_grants_first_strike_and_lifelink_with_another_aura() {
    assert_eq!(face_of_divinity(true), (4, true, true));
}

/// Controle: só a Face of Divinity presa: +2/+2, mas a própria Aura não
/// conta como "outra Aura".
#[test]
fn face_of_divinity_alone_only_pumps() {
    assert_eq!(face_of_divinity(false), (4, false, false));
}

const SHADOW_URCHIN: &str = "Whenever this creature attacks, blight 1.\nWhenever a creature you control with one or more counters on it dies, exile that many cards from the top of your library. Until your next end step, you may play those cards.";

/// Shadow Urchin: uma criatura do controlador com `counters` marcadores +1/+1
/// morre. Devolve (cards exilados do topo, cards exilados jogáveis).
fn shadow_urchin_exiles(counters: u32) -> (usize, usize) {
    use engine::types::ability::TargetRef;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Shadow Urchin", 3, 4, SHADOW_URCHIN);
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    if counters > 0 {
        s.with_counter(bear, CounterType::Plus1Plus1, counters);
    }
    let top: Vec<_> = (0..4)
        .map(|i| s.add_card_to_library_top(P0, &format!("Card {i}")))
        .collect();
    let murder = s
        .add_spell_to_hand_from_oracle(P0, "Assassinato", true, MURDER)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    flush_layers(&mut runner);
    assert!(try_cast(&mut runner, murder), "conjura a remoção");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(bear)),
            },
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    assert_eq!(st.objects[&bear].zone, Zone::Graveyard, "o Urso morreu");
    let exiled: Vec<_> = top
        .iter()
        .filter(|id| st.objects[id].zone == Zone::Exile)
        .collect();
    let playable = exiled
        .iter()
        .filter(|id| !st.objects[id].casting_permissions.is_empty())
        .count();
    (exiled.len(), playable)
}

/// CR 603.10a + CR 122.1: o Urso morreu com dois marcadores: exila os dois
/// cards do topo, e os dois podem ser jogados.
#[test]
fn shadow_urchin_exiles_as_many_cards_as_the_dying_creature_had_counters() {
    assert_eq!(shadow_urchin_exiles(2), (2, 2));
}

/// Controle: sem marcadores o gatilho não dispara e nada é exilado.
#[test]
fn shadow_urchin_ignores_a_creature_without_counters() {
    assert_eq!(shadow_urchin_exiles(0), (0, 0));
}

const FRUITCAKE_ELEMENTAL: &str = "Fruitcake Elemental is indestructible.\nAt the end of your turn, Fruitcake Elemental deals 7 damage to you.\n{3}: Target player gains control of Fruitcake Elemental.";

/// Fruitcake Elemental sob o controle de `owner`, no turno de P0: vai da
/// segunda fase principal até a etapa final de P0 resolvida. Devolve (vida de
/// P0, vida de P1).
fn fruitcake_end_of_turn(owner: PlayerId) -> (i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    s.add_creature_from_oracle(owner, "Fruitcake Elemental", 7, 7, FRUITCAKE_ELEMENTAL);
    let mut runner = s.build();
    flush_layers(&mut runner);
    for _ in 0..40 {
        let st = runner.state();
        if st.phase == Phase::End && st.stack.is_empty() {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    assert_eq!(st.phase, Phase::End, "chegou à etapa final");
    (st.players[0].life, st.players[1].life)
}

/// CR 513.1a: "At the end of your turn" é o começo da etapa final do turno do
/// controlador: ele leva 7.
#[test]
fn fruitcake_elemental_deals_seven_to_its_controller_at_their_end_step() {
    assert_eq!(fruitcake_end_of_turn(P0), (13, 20));
}

/// Controle: na etapa final de outro jogador, não acontece nada.
#[test]
fn fruitcake_elemental_does_nothing_at_an_opponents_end_step() {
    assert_eq!(fruitcake_end_of_turn(P1), (20, 20));
}

/// CR 702.12b: "is indestructible" — destruir não o tira do campo.
#[test]
fn fruitcake_elemental_is_indestructible() {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let cake = s
        .add_creature_from_oracle(P1, "Fruitcake Elemental", 7, 7, FRUITCAKE_ELEMENTAL)
        .id();
    let murder = s
        .add_spell_to_hand_from_oracle(P0, "Assassinato", true, MURDER)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    flush_layers(&mut runner);
    assert!(try_cast(&mut runner, murder), "conjura a remoção");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(cake)),
            },
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    assert_eq!(
        runner.state().objects[&murder].zone,
        Zone::Graveyard,
        "resolveu"
    );
    assert_eq!(runner.state().objects[&cake].zone, Zone::Battlefield);
}

const FLYWHEEL_RACER: &str = "Vigilance\n{T}: Add one mana of any color. Activate only if this permanent is a creature.\nCrew 1 (Tap any number of creatures you control with total power 1 or more: This Vehicle becomes an artifact creature until end of turn.)";

/// Flywheel Racer, tripulado ou não. Devolve (a habilidade de mana é oferecida,
/// mana no reservatório depois de ativá-la).
fn flywheel_racer_mana(crewed: bool) -> (bool, usize) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let racer = s
        .add_artifact_from_oracle(P0, "Flywheel Racer", FLYWHEEL_RACER)
        .with_subtypes(vec!["Vehicle"])
        .id();
    let crew = s.add_creature(P0, "Tripulante", 1, 1).id();
    let mut runner = s.build();
    {
        let obj = runner.state_mut().objects.get_mut(&racer).unwrap();
        if !obj
            .keywords
            .iter()
            .any(|k| matches!(k, Keyword::Crew { .. }))
        {
            obj.keywords.push(Keyword::Crew {
                power: 1,
                once_per_turn: None,
            });
        }
        obj.power = Some(3);
        obj.toughness = Some(2);
        obj.base_power = Some(3);
        obj.base_toughness = Some(2);
    }
    flush_layers(&mut runner);
    if crewed {
        runner
            .act(GameAction::CrewVehicle {
                vehicle_id: racer,
                creature_ids: vec![],
            })
            .expect("modo de tripular");
        runner
            .act(GameAction::CrewVehicle {
                vehicle_id: racer,
                creature_ids: vec![crew],
            })
            .expect("tripula");
        runner.advance_until_stack_empty();
    }
    if crewed {
        assert!(
            runner.state().objects[&racer]
                .card_types
                .core_types
                .contains(&engine::types::CoreType::Creature),
            "tripulado, o Vehicle é uma criatura"
        );
    }
    let selection =
        engine::game::mana_sources::activatable_mana_source_selections(runner.state(), P0)
            .into_iter()
            .find(|selection| selection.source.object_id == racer);
    let offered = selection.is_some();
    if let Some(selection) = selection {
        let _ = runner.act(GameAction::ActivateManaSource { selection });
        // A escolha da cor, se pedida, fica com a primeira opção legal.
        for _ in 0..4 {
            let st = runner.state();
            if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
                break;
            }
            let action = engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação");
            runner.act(action).expect("ação aceita");
        }
    }
    (offered, runner.state().players[0].mana_pool.total())
}

/// CR 602.1b + CR 702.122a: tripulado, o Vehicle é uma criatura, a habilidade
/// de mana pode ser ativada e gera um mana.
#[test]
fn flywheel_racer_taps_for_mana_once_crewed() {
    assert_eq!(flywheel_racer_mana(true), (true, 1));
}

/// Controle: sem tripular, não é criatura e a habilidade não pode ser ativada.
#[test]
fn flywheel_racer_cannot_tap_for_mana_uncrewed() {
    assert_eq!(flywheel_racer_mana(false), (false, 0));
}

// ---------------------------------------------------------------------------
// Sandstalker Moloch — "Flash / When this creature enters, if an opponent cast
// a blue and/or black spell this turn, look at the top four cards of your
// library. You may reveal a permanent card from among them and put it into
// your hand. Put the rest on the bottom of your library in a random order."
// ---------------------------------------------------------------------------

const SANDSTALKER_MOLOCH: &str = "Flash\nWhen this creature enters, if an opponent cast a blue and/or black spell this turn, look at the top four cards of your library. You may reveal a permanent card from among them and put it into your hand. Put the rest on the bottom of your library in a random order.";

/// P1 conjura um instantâneo (azul com `blue`, incolor sem) e P0 responde com
/// o Moloch (flash). Devolve (a escolha do topo foi oferecida, zona do Urso que
/// estava entre as quatro cartas do topo).
fn sandstalker_moloch(blue: bool) -> (bool, Zone, bool) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let cost = if blue {
        ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        }
    } else {
        free()
    };
    let theirs = s
        .add_spell_to_hand(P1, "Pesquisa", true)
        .with_mana_cost(cost)
        .from_oracle_text("Draw a card.")
        .id();
    let moloch = s
        .add_creature_to_hand_from_oracle(P0, "Sandstalker Moloch", 4, 2, SANDSTALKER_MOLOCH)
        .with_mana_cost(free())
        .id();
    let mut fundo = Vec::new();
    for i in 0..3 {
        fundo.push(s.add_card_to_library_top(P0, &format!("Fundo {i}")));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    fundo.reverse();
    let bear = s.add_creature_to_library_top(P0, "Urso", 2, 2).id();
    let mut instants = Vec::new();
    for i in 0..3 {
        instants.push(
            s.add_spell_to_library_top(P0, &format!("Instante {i}"), true)
                .id(),
        );
    }
    let mut runner = s.build();
    runner.act(GameAction::PassPriority).expect("P0 passa");
    if blue {
        give_mana(&mut runner, 1, &[ManaType::Blue]);
    }
    let mut commit = runner.cast(theirs).commit();
    commit.act(GameAction::PassPriority).expect("P1 passa");
    commit.cast(moloch).commit();
    let mut offered = false;
    for _ in 0..40 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => {
                offered = true;
                assert!(
                    selectable_cards.contains(&bear),
                    "o Urso é uma carta de permanente"
                );
                assert!(
                    instants.iter().all(|i| !selectable_cards.contains(i)),
                    "uma mágica instantânea não é carta de permanente"
                );
                GameAction::SelectCards { cards: vec![bear] }
            }
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    // "Put the rest on the bottom of your library": as três instantâneas olhadas
    // ficam abaixo das cartas que não foram olhadas.
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();
    let rest_on_bottom = library.len() == 6
        && library[..3] == fundo[..]
        && instants.iter().all(|i| library[3..].contains(i));
    let bear_zone = runner.state().objects[&bear].zone;
    (offered, bear_zone, rest_on_bottom || !offered)
}

/// CR 105.2 + CR 603.4: o oponente conjurou uma mágica azul neste turno, então
/// o Moloch olha o topo e o Urso vai para a mão.
#[test]
fn sandstalker_moloch_digs_after_an_opponents_blue_spell() {
    assert_eq!(sandstalker_moloch(true), (true, Zone::Hand, true));
}

/// Controle: a mágica do oponente é incolor, a condição falha e nada acontece.
#[test]
fn sandstalker_moloch_does_nothing_after_a_colorless_spell() {
    assert_eq!(sandstalker_moloch(false), (false, Zone::Library, true));
}

// ---------------------------------------------------------------------------
// Tevesh Szat, Doom of Fools — "[+1]: You may sacrifice another creature or
// planeswalker. If you do, draw two cards, then draw another card if the
// sacrificed permanent was a commander."
// ---------------------------------------------------------------------------

const TEVESH_SZAT: &str = "[+2]: Create two 0/1 black Thrull creature tokens.\n[+1]: You may sacrifice another creature or planeswalker. If you do, draw two cards, then draw another card if the sacrificed permanent was a commander.\n[−10]: Gain control of all commanders. Put all commanders from the command zone onto the battlefield under your control.";

/// P0 ativa o +1 do Tevesh e sacrifica sua única outra criatura, comandante
/// com `commander`. Devolve (zona da criatura, cards comprados).
fn tevesh_szat_plus_one(commander: bool) -> (Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let tevesh = s
        .add_planeswalker_from_oracle(P0, "Tevesh Szat, Doom of Fools", "Tevesh", 3, TEVESH_SZAT)
        .id();
    let victim = s.add_creature(P0, "Vítima", 2, 2).id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&victim)
        .unwrap()
        .is_commander = commander;
    let before = hand_size(&runner, P0);
    runner
        .activate(tevesh, 1)
        .accept_optional()
        .try_resolve()
        .expect("o +1 resolve");
    resolve_stack(&mut runner);
    let st = runner.state();
    (st.objects[&victim].zone, hand_size(&runner, P0) - before)
}

/// CR 903.3: a permanente sacrificada era um comandante (a designação é do
/// card), então o +1 compra três cards.
#[test]
fn tevesh_szat_draws_another_card_for_a_sacrificed_commander() {
    let (zone, drawn) = tevesh_szat_plus_one(true);
    assert_ne!(zone, Zone::Battlefield);
    assert_eq!(drawn, 3);
}

/// Controle: uma criatura comum sacrificada rende só os dois cards.
#[test]
fn tevesh_szat_draws_two_for_an_ordinary_creature() {
    assert_eq!(tevesh_szat_plus_one(false), (Zone::Graveyard, 2));
}

// ---------------------------------------------------------------------------
// Virulent Wound — "Put a -1/-1 counter on target creature. When that creature
// dies this turn, its controller gets a poison counter." O contador -1/-1 agora
// entra no registro de alvos declarados (Outmuscle), então "that creature" liga
// ao alvo 0; este teste garante que a carta continua jogando certo.
// ---------------------------------------------------------------------------

const VIRULENT_WOUND: &str = "Put a -1/-1 counter on target creature. When that creature dies this turn, its controller gets a poison counter.";

/// P0 conjura Virulent Wound numa criatura de P1 com resistência `toughness`.
/// Devolve (a criatura morreu, contadores de veneno de P1).
fn virulent_wound(toughness: i32) -> (bool, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Virulent Wound", true, VIRULENT_WOUND)
        .with_mana_cost(free())
        .id();
    let victim = s.add_creature(P1, "Vítima", 1, toughness).id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(victim)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (
        st.objects[&victim].zone != Zone::Battlefield,
        st.players[1].poison_counters,
    )
}

/// CR 603.7a + CR 704.5f: a criatura 1/1 morre com o contador -1/-1 e o gatilho
/// atrasado dá um contador de veneno ao controlador dela.
#[test]
fn virulent_wound_poisons_the_controller_of_the_creature_that_died() {
    assert_eq!(virulent_wound(1), (true, 1));
}

/// Controle: a criatura 1/2 sobrevive, o gatilho não dispara.
#[test]
fn virulent_wound_does_nothing_when_the_creature_survives() {
    assert_eq!(virulent_wound(2), (false, 0));
}

// ---------------------------------------------------------------------------
// Luxurious Locomotive — "Whenever this Vehicle attacks, create a Treasure
// token for each creature that crewed it this turn."
// ---------------------------------------------------------------------------

const LUXURIOUS_LOCOMOTIVE: &str = "Whenever this Vehicle attacks, create a Treasure token for each creature that crewed it this turn. (They're artifacts with \"{T}, Sacrifice this token: Add one mana of any color.\")\nCrew 1. Activate only once each turn. (Tap any number of creatures you control with total power 1 or more: This Vehicle becomes an artifact creature until end of turn.)";

/// P0 tripula a Locomotive com `crewers` dos seus dois 1/1; se `depart`, o
/// primeiro tripulante sai do campo antes do ataque. A Locomotive ataca P1.
/// Devolve quantos Tesouros P0 tem.
fn luxurious_locomotive(crewers: usize, depart: bool) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let loco = s
        .add_creature(P0, "Luxurious Locomotive", 6, 5)
        .as_artifact()
        .with_subtypes(vec!["Vehicle"])
        .from_oracle_text(LUXURIOUS_LOCOMOTIVE)
        .id();
    let crew: Vec<ObjectId> = (0..2)
        .map(|i| s.add_creature(P0, &format!("Tripulante {i}"), 1, 1).id())
        .collect();
    let mut runner = s.build();
    runner
        .act(GameAction::CrewVehicle {
            vehicle_id: loco,
            creature_ids: vec![],
        })
        .expect("abre a tripulação");
    runner
        .act(GameAction::CrewVehicle {
            vehicle_id: loco,
            creature_ids: crew[..crewers].to_vec(),
        })
        .expect("paga a tripulação");
    runner.advance_until_stack_empty();
    if depart {
        let mut events = Vec::new();
        engine::game::zones::move_to_zone(
            runner.state_mut(),
            crew[0],
            Zone::Graveyard,
            &mut events,
        );
    }
    let treasures = |runner: &GameRunner| {
        runner
            .state()
            .objects
            .values()
            .filter(|o| {
                o.zone == Zone::Battlefield
                    && o.controller == P0
                    && o.card_types.subtypes.iter().any(|t| t == "Treasure")
            })
            .count()
    };
    runner.advance_to_combat();
    let mut declared = false;
    for _ in 0..40 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => {
                declared = true;
                GameAction::DeclareAttackers {
                    attacks: vec![(loco, engine::game::combat::AttackTarget::Player(P1))],
                    bands: vec![],
                }
            }
            WaitingFor::Priority { .. } if declared && st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    treasures(&runner)
}

/// CR 702.122c + CR 400.7: dois 1/1 tripularam; um deles morreu antes do
/// ataque, mas ainda "tripulou neste turno", então saem dois Tesouros.
#[test]
fn luxurious_locomotive_counts_a_crewer_that_left_the_battlefield() {
    assert_eq!(luxurious_locomotive(2, true), 2);
}

/// Controle: só um 1/1 tripulou, sai um Tesouro.
#[test]
fn luxurious_locomotive_makes_one_treasure_for_one_crewer() {
    assert_eq!(luxurious_locomotive(1, false), 1);
}

// ---------------------------------------------------------------------------
// Devorar (CR 702.82b): "it devoured" são as permanentes sacrificadas pela
// habilidade de devorar quando a criatura entrou. Skullmulcher, Marrow Chomper,
// Tar Fiend, Voracious Dragon e Hellkite Hatchling leem esse registro.
// ---------------------------------------------------------------------------

const DEVOUR_1: &str = "Devour 1 (As this creature enters, you may sacrifice any number of creatures. It enters with that many +1/+1 counters on it.)";
const DEVOUR_2: &str = "Devour 2 (As this creature enters, you may sacrifice any number of creatures. It enters with twice that many +1/+1 counters on it.)";

/// Conjura `spell`, sacrifica `devoured` na escolha do devorar e resolve a
/// pilha; nas outras perguntas prefere a ação que cita `prefer`.
fn cast_devouring(runner: &mut GameRunner, spell: ObjectId, devoured: &[ObjectId], prefer: &str) {
    assert!(
        try_cast(runner, spell),
        "a criatura com devorar é conjurável"
    );
    for _ in 0..80 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::EffectZoneChoice { .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: devoured.to_vec(),
                    })
                    .expect("escolhe o que devorar");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(prefer))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
}

fn plus_counters(runner: &GameRunner, object: ObjectId) -> u32 {
    runner.state().objects[&object]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// Skullmulcher devora `n` das duas criaturas: compra um card por criatura
/// devorada e entra com `n` marcadores +1/+1.
fn skullmulcher(n: usize) -> (usize, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Topo 1", "Topo 2", "Topo 3"]);
    let fodder = [
        s.add_creature(P0, "Lacaio A", 1, 1).id(),
        s.add_creature(P0, "Lacaio B", 1, 1).id(),
    ];
    let text = format!(
        "{DEVOUR_1}\nWhen this creature enters, draw a card for each creature it devoured."
    );
    let spell = s
        .add_creature_to_hand(P0, "Skullmulcher", 3, 3)
        .from_oracle_text_with_keywords(&["Devour"], &text)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let before = hand_size(&runner, P0);
    cast_devouring(&mut runner, spell, &fodder[..n], "PlayerId(1)");
    (
        hand_size(&runner, P0) + 1 - before,
        plus_counters(&runner, spell),
    )
}

#[test]
fn skullmulcher_draws_a_card_for_each_creature_it_devoured() {
    assert_eq!(skullmulcher(2), (2, 2));
}

#[test]
fn skullmulcher_devouring_nothing_draws_nothing() {
    assert_eq!(skullmulcher(0), (0, 0));
}

/// Marrow Chomper (devorar 2): 2 de vida por criatura devorada.
fn marrow_chomper(n: usize) -> (i32, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let fodder = [
        s.add_creature(P0, "Lacaio A", 1, 1).id(),
        s.add_creature(P0, "Lacaio B", 1, 1).id(),
    ];
    let text = format!(
        "{DEVOUR_2}\nWhen this creature enters, you gain 2 life for each creature it devoured."
    );
    let spell = s
        .add_creature_to_hand(P0, "Marrow Chomper", 3, 3)
        .from_oracle_text_with_keywords(&["Devour"], &text)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    cast_devouring(&mut runner, spell, &fodder[..n], "PlayerId(1)");
    (life(&runner, P0), plus_counters(&runner, spell))
}

#[test]
fn marrow_chomper_gains_two_life_for_each_creature_it_devoured() {
    assert_eq!(marrow_chomper(2), (24, 4));
}

#[test]
fn marrow_chomper_devouring_nothing_gains_nothing() {
    assert_eq!(marrow_chomper(0), (20, 0));
}

/// Tar Fiend: o jogador alvo descarta um card por criatura devorada.
fn tar_fiend(n: usize) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_cards_in_hand(P1, &["Mão 1", "Mão 2", "Mão 3"]);
    let fodder = [
        s.add_creature(P0, "Lacaio A", 1, 1).id(),
        s.add_creature(P0, "Lacaio B", 1, 1).id(),
    ];
    let text = format!(
        "{DEVOUR_2}\nWhen this creature enters, target player discards a card for each creature it devoured."
    );
    let spell = s
        .add_creature_to_hand(P0, "Tar Fiend", 4, 4)
        .from_oracle_text_with_keywords(&["Devour"], &text)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    cast_devouring(&mut runner, spell, &fodder[..n], "PlayerId(1)");
    hand_size(&runner, P1)
}

#[test]
fn tar_fiend_target_discards_a_card_for_each_creature_it_devoured() {
    assert_eq!(tar_fiend(2), 1);
}

#[test]
fn tar_fiend_devouring_nothing_discards_nothing() {
    assert_eq!(tar_fiend(0), 3);
}

/// Voracious Dragon devora uma ficha de Goblin e/ou um Elfo: causa ao
/// oponente o dobro do número de Goblins devorados. A ficha deixou de existir,
/// mas o registro guarda o que ela era (CR 400.7).
fn voracious_dragon(devour_goblin: bool) -> (i32, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let goblin = s
        .add_creature(P0, "Ficha Goblin", 1, 1)
        .with_subtypes(vec!["Goblin"])
        .id();
    let elf = s
        .add_creature(P0, "Elfo", 1, 1)
        .with_subtypes(vec!["Elf"])
        .id();
    let text = format!(
        "Flying\n{DEVOUR_1}\nWhen this creature enters, it deals damage to any target equal to twice the number of Goblins it devoured."
    );
    let spell = s
        .add_creature_to_hand(P0, "Voracious Dragon", 4, 4)
        .from_oracle_text_with_keywords(&["Flying", "Devour"], &text)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&goblin)
        .unwrap()
        .is_token = true;
    let devoured: Vec<ObjectId> = if devour_goblin {
        vec![goblin, elf]
    } else {
        vec![elf]
    };
    cast_devouring(&mut runner, spell, &devoured, "PlayerId(1)");
    (life(&runner, P1), plus_counters(&runner, spell))
}

#[test]
fn voracious_dragon_deals_twice_the_goblins_it_devoured() {
    assert_eq!(voracious_dragon(true), (18, 2));
}

#[test]
fn voracious_dragon_without_a_devoured_goblin_deals_nothing() {
    assert_eq!(voracious_dragon(false), (20, 1));
}

/// Hellkite Hatchling tem voar e atropelar só se devorou uma criatura.
fn hellkite_hatchling(devour: bool) -> (bool, bool) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let fodder = s.add_creature(P0, "Lacaio", 1, 1).id();
    let text =
        format!("{DEVOUR_1}\nThis creature has flying and trample if it devoured a creature.");
    let spell = s
        .add_creature_to_hand(P0, "Hellkite Hatchling", 2, 2)
        .from_oracle_text_with_keywords(&["Devour"], &text)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let devoured: Vec<ObjectId> = if devour { vec![fodder] } else { vec![] };
    cast_devouring(&mut runner, spell, &devoured, "PlayerId(1)");
    let keywords = &runner.state().objects[&spell].keywords;
    (
        keywords.contains(&Keyword::Flying),
        keywords.contains(&Keyword::Trample),
    )
}

#[test]
fn hellkite_hatchling_has_flying_and_trample_after_devouring() {
    assert_eq!(hellkite_hatchling(true), (true, true));
}

#[test]
fn hellkite_hatchling_without_devouring_has_neither() {
    assert_eq!(hellkite_hatchling(false), (false, false));
}

// ---------------------------------------------------------------------------
// Ursine Monstrosity — "At the beginning of combat on your turn, mill a card and
// choose an opponent at random. This creature attacks that player this combat if
// able. Until end of turn, this creature gains indestructible and gets +1/+1 for
// each card type among cards in your graveyard."

const URSINE_MONSTROSITY: &str = "Trample\nAt the beginning of combat on your turn, mill a card and choose an opponent at random. This creature attacks that player this combat if able. Until end of turn, this creature gains indestructible and gets +1/+1 for each card type among cards in your graveyard.";

/// O topo do grimório de P0 é um terreno (a carta moída). Com `stocked`, o
/// cemitério de P0 já tem uma criatura e uma mágica instantânea. Devolve
/// (poder, resistência, indestrutível, "não atacar" foi recusado), lidos na
/// declaração de atacantes.
fn ursine_monstrosity(stocked: bool) -> (i32, i32, bool, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    let milled = s.add_land_to_library_top(P0, "Floresta").id();
    if stocked {
        s.add_creature_to_graveyard(P0, "Urso Velho", 2, 2);
        s.add_spell_to_graveyard(P0, "Choque", true);
    }
    let bear = s
        .add_creature_from_oracle(P0, "Ursine Monstrosity", 3, 3, URSINE_MONSTROSITY)
        .id();
    let mut runner = s.build();
    runner.advance_to_combat();
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ),
        "{:?}",
        runner.state().waiting_for
    );
    assert_eq!(runner.state().objects[&milled].zone, Zone::Graveyard);
    let o = &runner.state().objects[&bear];
    let out = (
        o.power.unwrap_or_default(),
        o.toughness.unwrap_or_default(),
        o.has_keyword(&engine::types::keywords::Keyword::Indestructible),
    );
    let refused_no_attack = runner.declare_attackers(&[]).is_err();
    (out.0, out.1, out.2, refused_no_attack)
}

/// CR 701.17a + CR 205.2a + CR 508.1d: mói o terreno; o cemitério tem terreno,
/// criatura e mágica instantânea (3 tipos) → 6/6 indestrutível, obrigada a atacar.
#[test]
fn ursine_monstrosity_counts_card_types_among_graveyard_cards() {
    assert_eq!(ursine_monstrosity(true), (6, 6, true, true));
}

/// Controle: só o terreno moído no cemitério (1 tipo) → 4/4.
#[test]
fn ursine_monstrosity_with_only_the_milled_land_gets_plus_one() {
    assert_eq!(ursine_monstrosity(false), (4, 4, true, true));
}

// ---------------------------------------------------------------------------
// Rulebreaker — "A deck with this commander can have <cards> of any color identity
// and any basic land cards." (Seluma, Light of Aysen; Valko Indorian; The
// Everforger). The deck-construction sentence is read into the commander's
// color-identity exemption and the Commander validators admit the cards it names.

/// MTGJSON AtomicCards 5.3.0+20261218 records (printings, rulings, foreign data and
/// identifiers left out: the card-data build reads none of them).
const RULEBREAKER_RECORDS: &str = r#"
[
 {
  "colorIdentity": [
   "W"
  ],
  "colors": [
   "W"
  ],
  "convertedManaCost": 5.0,
  "identifiers": {},
  "keywords": [
   "Flying",
   "Rulebreaker"
  ],
  "layout": "normal",
  "leadershipSkills": {
   "brawl": false,
   "commander": true,
   "oathbreaker": false,
   "pauper_commander": false,
   "predh": false
  },
  "legalities": {
   "commander": "Legal",
   "duel": "Legal",
   "oathbreaker": "Legal"
  },
  "manaCost": "{4}{W}",
  "manaValue": 5.0,
  "name": "Seluma, Light of Aysen",
  "power": "4",
  "subtypes": [
   "Angel",
   "Warrior"
  ],
  "supertypes": [
   "Legendary"
  ],
  "text": "Rulebreaker — A deck with this commander can have Angel cards of any color identity and any basic land cards.\nFlying\nWhenever Seluma deals combat damage to a player, return target Angel creature card from your graveyard to the battlefield.",
  "toughness": "4",
  "type": "Legendary Creature — Angel Warrior",
  "types": [
   "Creature"
  ]
 },
 {
  "colorIdentity": [
   "B"
  ],
  "colors": [
   "B"
  ],
  "convertedManaCost": 4.0,
  "identifiers": {},
  "keywords": [
   "Rulebreaker"
  ],
  "layout": "normal",
  "leadershipSkills": {
   "brawl": false,
   "commander": true,
   "oathbreaker": false,
   "pauper_commander": false,
   "predh": false
  },
  "legalities": {
   "commander": "Legal",
   "duel": "Legal",
   "oathbreaker": "Legal"
  },
  "manaCost": "{3}{B}",
  "manaValue": 4.0,
  "name": "Valko Indorian",
  "power": "2",
  "subtypes": [
   "Human",
   "Wizard"
  ],
  "supertypes": [
   "Legendary"
  ],
  "text": "Rulebreaker — A deck with this commander can have Phyrexian cards of any color identity and any basic land cards.\nPhyrexian creatures you control have menace and lifelink.",
  "toughness": "4",
  "type": "Legendary Creature — Human Wizard",
  "types": [
   "Creature"
  ]
 },
 {
  "colorIdentity": [],
  "colors": [],
  "convertedManaCost": 6.0,
  "identifiers": {},
  "keywords": [
   "Rulebreaker"
  ],
  "layout": "normal",
  "leadershipSkills": {
   "brawl": false,
   "commander": true,
   "oathbreaker": false,
   "pauper_commander": false,
   "predh": false
  },
  "legalities": {
   "commander": "Legal",
   "duel": "Legal",
   "oathbreaker": "Legal"
  },
  "manaCost": "{6}",
  "manaValue": 6.0,
  "name": "The Everforger",
  "power": "4",
  "subtypes": [
   "Construct"
  ],
  "supertypes": [
   "Legendary"
  ],
  "text": "Rulebreaker — A deck with this commander can have artifact creature and Equipment cards of any color identity and any basic land cards.\nWhenever you cast an artifact creature or Equipment spell, you may copy that spell. Do this only once each turn. (The copy becomes a token.)",
  "toughness": "5",
  "type": "Legendary Artifact Creature — Construct",
  "types": [
   "Artifact",
   "Creature"
  ]
 },
 {
  "colorIdentity": [
   "R",
   "W"
  ],
  "colors": [
   "R",
   "W"
  ],
  "convertedManaCost": 6.0,
  "identifiers": {},
  "keywords": [
   "Flying",
   "Haste",
   "Vigilance"
  ],
  "layout": "normal",
  "leadershipSkills": {
   "brawl": false,
   "commander": true,
   "oathbreaker": false,
   "pauper_commander": false,
   "predh": false
  },
  "legalities": {
   "alchemy": "Legal",
   "brawl": "Legal",
   "commander": "Legal",
   "competitivebrawl": "Legal",
   "duel": "Legal",
   "future": "Legal",
   "gladiator": "Legal",
   "historic": "Legal",
   "legacy": "Legal",
   "modern": "Legal",
   "oathbreaker": "Legal",
   "penny": "Legal",
   "pioneer": "Legal",
   "standard": "Legal",
   "standardbrawl": "Legal",
   "timeless": "Legal",
   "vintage": "Legal"
  },
  "manaCost": "{2}{R}{R}{W}{W}",
  "manaValue": 6.0,
  "name": "Aurelia, the Warleader",
  "power": "3",
  "subtypes": [
   "Angel"
  ],
  "supertypes": [
   "Legendary"
  ],
  "text": "Flying, vigilance, haste\nWhenever Aurelia attacks for the first time each turn, untap all creatures you control. After this phase, there is an additional combat phase.",
  "toughness": "4",
  "type": "Legendary Creature — Angel",
  "types": [
   "Creature"
  ]
 },
 {
  "colorIdentity": [
   "R"
  ],
  "colors": [
   "R"
  ],
  "convertedManaCost": 5.0,
  "identifiers": {},
  "keywords": [
   "Haste"
  ],
  "layout": "normal",
  "leadershipSkills": {
   "brawl": false,
   "commander": true,
   "oathbreaker": false,
   "pauper_commander": false,
   "predh": false
  },
  "legalities": {
   "brawl": "Legal",
   "commander": "Legal",
   "competitivebrawl": "Legal",
   "duel": "Legal",
   "gladiator": "Legal",
   "historic": "Legal",
   "legacy": "Legal",
   "modern": "Legal",
   "oathbreaker": "Legal",
   "penny": "Legal",
   "pioneer": "Legal",
   "timeless": "Legal",
   "vintage": "Legal"
  },
  "manaCost": "{3}{R}{R}",
  "manaValue": 5.0,
  "name": "Urabrask, Heretic Praetor",
  "power": "4",
  "subtypes": [
   "Phyrexian",
   "Praetor"
  ],
  "supertypes": [
   "Legendary"
  ],
  "text": "Haste\nAt the beginning of your upkeep, exile the top card of your library. You may play it this turn.\nAt the beginning of each opponent's upkeep, the next time they would draw a card this turn, instead they exile the top card of their library. They may play it this turn.",
  "toughness": "4",
  "type": "Legendary Creature — Phyrexian Praetor",
  "types": [
   "Creature"
  ]
 },
 {
  "colorIdentity": [
   "R"
  ],
  "colors": [
   "R"
  ],
  "convertedManaCost": 6.0,
  "identifiers": {},
  "keywords": [
   "Equip",
   "Flash"
  ],
  "layout": "normal",
  "legalities": {
   "brawl": "Legal",
   "commander": "Legal",
   "competitivebrawl": "Legal",
   "duel": "Legal",
   "gladiator": "Legal",
   "historic": "Legal",
   "legacy": "Legal",
   "modern": "Legal",
   "oathbreaker": "Legal",
   "pioneer": "Legal",
   "timeless": "Legal",
   "vintage": "Legal"
  },
  "manaCost": "{4}{R}{R}",
  "manaValue": 6.0,
  "name": "Embercleave",
  "subtypes": [
   "Equipment"
  ],
  "supertypes": [
   "Legendary"
  ],
  "text": "Flash\nThis spell costs {1} less to cast for each attacking creature you control.\nWhen Embercleave enters, attach it to target creature you control.\nEquipped creature gets +1/+1 and has double strike and trample.\nEquip {3}",
  "type": "Legendary Artifact — Equipment",
  "types": [
   "Artifact"
  ]
 },
 {
  "colorIdentity": [
   "W"
  ],
  "colors": [
   "W"
  ],
  "convertedManaCost": 1.0,
  "identifiers": {},
  "layout": "normal",
  "legalities": {
   "brawl": "Legal",
   "commander": "Legal",
   "competitivebrawl": "Legal",
   "duel": "Legal",
   "gladiator": "Legal",
   "historic": "Legal",
   "legacy": "Legal",
   "modern": "Legal",
   "oathbreaker": "Legal",
   "timeless": "Legal",
   "vintage": "Legal"
  },
  "manaCost": "{W}",
  "manaValue": 1.0,
  "name": "Esper Sentinel",
  "power": "1",
  "subtypes": [
   "Human",
   "Soldier"
  ],
  "supertypes": [],
  "text": "Whenever an opponent casts their first noncreature spell each turn, draw a card unless that player pays {X}, where X is this creature's power.",
  "toughness": "1",
  "type": "Artifact Creature — Human Soldier",
  "types": [
   "Artifact",
   "Creature"
  ]
 },
 {
  "colorIdentity": [
   "R"
  ],
  "colors": [
   "R"
  ],
  "convertedManaCost": 1.0,
  "identifiers": {},
  "layout": "normal",
  "legalities": {
   "brawl": "Legal",
   "commander": "Legal",
   "competitivebrawl": "Legal",
   "duel": "Legal",
   "gladiator": "Legal",
   "historic": "Banned",
   "legacy": "Legal",
   "modern": "Legal",
   "oathbreaker": "Legal",
   "oldschool": "Legal",
   "pauper": "Legal",
   "paupercommander": "Legal",
   "predh": "Legal",
   "premodern": "Legal",
   "timeless": "Legal",
   "vintage": "Legal"
  },
  "manaCost": "{R}",
  "manaValue": 1.0,
  "name": "Lightning Bolt",
  "subtypes": [],
  "supertypes": [],
  "text": "Lightning Bolt deals 3 damage to any target.",
  "type": "Instant",
  "types": [
   "Instant"
  ]
 },
 {
  "colorIdentity": [
   "R"
  ],
  "colors": [],
  "convertedManaCost": 0.0,
  "identifiers": {},
  "layout": "normal",
  "legalities": {
   "alchemy": "Legal",
   "brawl": "Legal",
   "commander": "Legal",
   "competitivebrawl": "Legal",
   "duel": "Legal",
   "future": "Legal",
   "gladiator": "Legal",
   "historic": "Legal",
   "legacy": "Legal",
   "modern": "Legal",
   "oathbreaker": "Legal",
   "oldschool": "Legal",
   "pauper": "Legal",
   "paupercommander": "Legal",
   "penny": "Legal",
   "pioneer": "Legal",
   "predh": "Legal",
   "premodern": "Legal",
   "standard": "Legal",
   "standardbrawl": "Legal",
   "timeless": "Legal",
   "vintage": "Legal"
  },
  "manaValue": 0.0,
  "name": "Mountain",
  "producedMana": [
   "R"
  ],
  "subtypes": [
   "Mountain"
  ],
  "supertypes": [
   "Basic"
  ],
  "text": "({T}: Add {R}.)",
  "type": "Basic Land — Mountain",
  "types": [
   "Land"
  ]
 }
]"#;

/// Every Rulebreaker row's card, built through the card-data build.
fn rulebreaker_db() -> &'static engine::database::CardDatabase {
    static DATABASE: std::sync::OnceLock<engine::database::CardDatabase> =
        std::sync::OnceLock::new();
    DATABASE.get_or_init(|| {
        let records: Vec<serde_json::Value> =
            serde_json::from_str(RULEBREAKER_RECORDS).expect("the records parse");
        let mut export = serde_json::Map::new();
        for record in records {
            let legalities = record["legalities"].clone();
            let atomic: engine::database::mtgjson::AtomicCard =
                serde_json::from_value(record).expect("an MTGJSON-shaped record deserializes");
            let face = engine::database::synthesis::build_oracle_face(&atomic, None);
            let mut entry = serde_json::to_value(&face).expect("a card face serializes");
            entry["legalities"] = legalities;
            export.insert(face.name.to_lowercase(), entry);
        }
        engine::database::CardDatabase::from_json_str(
            &serde_json::Value::Object(export).to_string(),
        )
        .expect("the test card export loads")
    })
}

/// A 100-card Commander deck: `commander`, `cards`, and Mountains to fill it. Returns
/// (full validator verdict, summary verdict, game-creation gate) and the full
/// validator's reasons.
fn rulebreaker_deck(commander: &str, cards: &[&str]) -> (bool, bool, bool, Vec<String>) {
    use engine::game::deck_validation::{
        evaluate_deck_compatibility, evaluate_deck_format_gate, DeckCompatibilityRequest,
    };
    use engine::types::format::{GameFormat, SelectedFormat};
    let mut main_deck: Vec<String> = cards.iter().map(|card| card.to_string()).collect();
    main_deck.resize(99, "Mountain".to_string());
    let request = DeckCompatibilityRequest {
        main_deck,
        commander: vec![commander.to_string()],
        selected_format: Some(SelectedFormat::Tag(GameFormat::Commander)),
        ..Default::default()
    };
    let summary_request = DeckCompatibilityRequest {
        summary_only: true,
        ..request.clone()
    };
    let full = evaluate_deck_compatibility(rulebreaker_db(), &request);
    let summary = evaluate_deck_compatibility(rulebreaker_db(), &summary_request);
    let gate = evaluate_deck_format_gate(rulebreaker_db(), &request);
    (
        full.selected_format_compatible == Some(true),
        summary.selected_format_compatible == Some(true),
        gate.compatible,
        full.selected_format_reasons,
    )
}

/// CR 903.5c + CR 903.4: the Angel (red-white) and the Mountains (red) are outside
/// Seluma's white identity, but its Rulebreaker exemption names Angel cards and basic
/// land cards, so every validator admits the deck.
#[test]
fn seluma_admits_off_identity_angels_and_basic_lands() {
    let (full, summary, gate, reasons) =
        rulebreaker_deck("Seluma, Light of Aysen", &["Aurelia, the Warleader"]);
    assert!(full && summary && gate, "{reasons:?}");
}

/// Controle: a red instant is neither an Angel nor a basic land, so it is still a
/// CR 903.5c violation for every validator.
#[test]
fn seluma_still_refuses_an_off_identity_card_it_does_not_name() {
    let (full, summary, gate, reasons) = rulebreaker_deck(
        "Seluma, Light of Aysen",
        &["Aurelia, the Warleader", "Lightning Bolt"],
    );
    assert!(!full && !summary && !gate);
    assert_eq!(
        reasons,
        vec!["Cards outside commander's color identity: Lightning Bolt".to_string()]
    );
}

/// Valko Indorian names Phyrexian cards: the red Phyrexian Praetor is admitted.
#[test]
fn valko_indorian_admits_off_identity_phyrexian_cards() {
    let (full, summary, gate, reasons) =
        rulebreaker_deck("Valko Indorian", &["Urabrask, Heretic Praetor"]);
    assert!(full && summary && gate, "{reasons:?}");
}

/// The Everforger names "artifact creature and Equipment cards" — the union of the
/// two: a white artifact creature and a red Equipment are both admitted, a red
/// instant is not.
#[test]
fn the_everforger_admits_artifact_creatures_and_equipment_only() {
    let (full, summary, gate, reasons) =
        rulebreaker_deck("The Everforger", &["Esper Sentinel", "Embercleave"]);
    assert!(full && summary && gate, "{reasons:?}");
    let (full, _, gate, reasons) = rulebreaker_deck(
        "The Everforger",
        &["Esper Sentinel", "Embercleave", "Lightning Bolt"],
    );
    assert!(!full && !gate);
    assert_eq!(
        reasons,
        vec!["Cards outside commander's color identity: Lightning Bolt".to_string()]
    );
}

/// Controle de comandante: sem Rulebreaker, o Anjo vermelho-branco fica fora da
/// identidade preta de Valko (Valko só isenta Phyrexians).
#[test]
fn valko_indorian_does_not_admit_an_angel() {
    let (full, _, _, reasons) = rulebreaker_deck("Valko Indorian", &["Aurelia, the Warleader"]);
    assert!(!full);
    assert_eq!(
        reasons,
        vec!["Cards outside commander's color identity: Aurelia, the Warleader".to_string()]
    );
}

const VALKO_INDORIAN: &str = "Rulebreaker — A deck with this commander can have Phyrexian cards of any color identity and any basic land cards.\nPhyrexian creatures you control have menace and lifelink.";

/// CR 613.1f + CR 702.111a + CR 702.15a: em jogo, as criaturas Phyrexian de Valko
/// ganham ameaça e vínculo com a vida; o Urso (não Phyrexian) não ganha nada.
#[test]
fn valko_indorian_grants_menace_and_lifelink_to_phyrexians_only() {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Valko Indorian", 2, 4, VALKO_INDORIAN)
        .with_subtypes(vec!["Human", "Wizard"]);
    let horror = s
        .add_creature(P0, "Horror", 2, 2)
        .with_subtypes(vec!["Phyrexian", "Horror"])
        .id();
    let bear = s
        .add_creature(P0, "Urso", 2, 2)
        .with_subtypes(vec!["Bear"])
        .id();
    let mut runner = s.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let has = |id: ObjectId, kw: Keyword| runner.state().objects[&id].has_keyword(&kw);
    assert!(has(horror, Keyword::Menace) && has(horror, Keyword::Lifelink));
    assert!(!has(bear, Keyword::Menace) && !has(bear, Keyword::Lifelink));
}

const SELUMA: &str = "Rulebreaker — A deck with this commander can have Angel cards of any color identity and any basic land cards.\nFlying\nWhenever Seluma deals combat damage to a player, return target Angel creature card from your graveyard to the battlefield.";

/// Seluma ataca P1 sem bloqueio. O cemitério de P0 tem um "Anjo Caído" (Anjo) se
/// `with_angel`, e sempre um "Urso Morto" (não Anjo). Devolve (zona do Anjo,
/// zona do Urso, vida de P1).
fn seluma(with_angel: bool) -> (Option<Zone>, Zone, i32) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2"]);
    s.with_library_top(P1, &["B1", "B2"]);
    let angel = with_angel.then(|| {
        s.add_creature_to_graveyard(P0, "Anjo Caído", 3, 3)
            .with_subtypes(vec!["Angel"])
            .id()
    });
    let bear = s
        .add_creature_to_graveyard(P0, "Urso Morto", 2, 2)
        .with_subtypes(vec!["Bear"])
        .id();
    let seluma = s
        .add_creature_from_oracle(P0, "Seluma, Light of Aysen", 4, 4, SELUMA)
        .with_subtypes(vec!["Angel", "Warrior"])
        .id();
    let mut runner = s.build();
    {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&seluma).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(seluma, AttackTarget::Player(P1))])
        .expect("Seluma ataca");
    for _ in 0..60 {
        let st = runner.state();
        if matches!(st.phase, Phase::EndCombat | Phase::PostCombatMain) && st.stack.is_empty() {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .first()
                .cloned()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("responde");
    }
    (
        angel.map(|id| runner.state().objects[&id].zone),
        runner.state().objects[&bear].zone,
        life(&runner, P1),
    )
}

/// CR 510.2 + CR 603.2: o dano de combate a P1 dispara Seluma, que devolve o Anjo
/// do cemitério ao campo de batalha.
#[test]
fn seluma_returns_an_angel_card_after_combat_damage() {
    assert_eq!(seluma(true), (Some(Zone::Battlefield), Zone::Graveyard, 16));
}

/// Controle: sem Anjo no cemitério, o Urso (não Anjo) não é alvo e fica lá.
#[test]
fn seluma_never_returns_a_non_angel() {
    assert_eq!(seluma(false), (None, Zone::Graveyard, 16));
}

const THE_EVERFORGER: &str = "Rulebreaker — A deck with this commander can have artifact creature and Equipment cards of any color identity and any basic land cards.\nWhenever you cast an artifact creature or Equipment spell, you may copy that spell. Do this only once each turn. (The copy becomes a token.)";

/// Com The Everforger no campo, P0 conjura dois "Golem" (criatura artefato).
/// Devolve quantos Golems há no campo depois de cada mágica.
fn the_everforger() -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "The Everforger", 4, 5, THE_EVERFORGER)
        .as_artifact_creature();
    let first = s
        .add_creature_to_hand(P0, "Golem", 2, 2)
        .as_artifact_creature()
        .with_mana_cost(free())
        .id();
    let second = s
        .add_creature_to_hand(P0, "Golem", 2, 2)
        .as_artifact_creature()
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let golems = |runner: &GameRunner| {
        runner
            .state()
            .battlefield
            .iter()
            .filter(|id| runner.state().objects[*id].name == "Golem")
            .count()
    };
    runner.cast(first).accept_optional().resolve();
    resolve_stack(&mut runner);
    let after_first = golems(&runner);
    runner.cast(second).accept_optional().resolve();
    resolve_stack(&mut runner);
    (after_first, golems(&runner))
}

/// CR 707.10 + CR 707.10f: a primeira mágica de criatura artefato do turno é
/// copiada (a cópia vira ficha); "Do this only once each turn" — a segunda não.
#[test]
fn the_everforger_copies_only_the_first_artifact_creature_spell_each_turn() {
    assert_eq!(the_everforger(), (2, 3));
}

// ---------------------------------------------------------------------------
// Ingenious Mastery — {X}{2}{U} Sorcery
// You may pay {2}{U} rather than pay this spell's mana cost.
// If the {2}{U} cost was paid, you draw three cards, then an opponent creates
// two Treasure tokens and they scry 2. If that cost wasn't paid, you draw X
// cards.
// ---------------------------------------------------------------------------

const INGENIOUS_MASTERY: &str = "You may pay {2}{U} rather than pay this spell's mana cost.\nIf the {2}{U} cost was paid, you draw three cards, then an opponent creates two Treasure tokens and they scry 2. If that cost wasn't paid, you draw X cards.";

/// Conjura Ingenious Mastery pagando (`true`) ou não (`false`, com X = 2) o
/// custo alternativo. Devolve (cartas compradas por P0, Treasures de P1,
/// cartas que P1 viu no scry).
fn ingenious_mastery(alternative: bool) -> (usize, usize, usize) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A", "B", "C", "D", "E"]);
    s.with_library_top(P1, &["F", "G", "H"]);
    let spell = {
        let mut b =
            s.add_spell_to_hand_from_oracle(P0, "Ingenious Mastery", true, INGENIOUS_MASTERY);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Blue],
            generic: 2,
        });
        b.id()
    };
    let mut runner = s.build();
    if alternative {
        give_mana(
            &mut runner,
            0,
            &[ManaType::Colorless, ManaType::Colorless, ManaType::Blue],
        );
    } else {
        give_mana(
            &mut runner,
            0,
            &[
                ManaType::Colorless,
                ManaType::Colorless,
                ManaType::Colorless,
                ManaType::Colorless,
                ManaType::Blue,
            ],
        );
    }
    let hand_before = hand_size(&runner, P0) - 1;
    assert!(try_cast(&mut runner, spell), "a mágica é conjurada");
    let mut scried = 0;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalCostChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalCost {
                        index: if alternative { 0 } else { 1 },
                    })
                    .expect("decide o custo alternativo");
            }
            WaitingFor::ChooseXValue { .. } => {
                runner.act(GameAction::ChooseX { value: 2 }).expect("X = 2");
            }
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("paga");
            }
            WaitingFor::ScryChoice { player, cards } => {
                assert_eq!(
                    player, P1,
                    "quem faz o scry é o oponente que criou os Treasures"
                );
                scried = cards.len();
                runner
                    .act(GameAction::SelectCards { cards })
                    .expect("mantém no topo");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    let treasures = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let o = &runner.state().objects[id];
            o.controller == P1 && o.name == "Treasure"
        })
        .count();
    (hand_size(&runner, P0) - hand_before, treasures, scried)
}

/// CR 118.9 + CR 608.2c: com o custo alternativo pago, P0 compra três, o
/// oponente cria dois Treasures e é ele quem faz scry 2.
#[test]
fn ingenious_mastery_alternative_cost_draws_three_and_opponent_scries() {
    assert_eq!(ingenious_mastery(true), (3, 2, 2));
}

/// CR 118.9: sem o custo alternativo, só "you draw X cards" (X = 2) acontece.
#[test]
fn ingenious_mastery_normal_cost_draws_x_only() {
    assert_eq!(ingenious_mastery(false), (2, 0, 0));
}

// ---------------------------------------------------------------------------
// Scalpelexis — {4}{U} Creature — Beast 1/5
// Flying
// Whenever this creature deals combat damage to a player, that player exiles
// the top four cards of their library. If two or more of those cards have the
// same name, repeat this process.
// ---------------------------------------------------------------------------

const SCALPELEXIS: &str = "Flying\nWhenever this creature deals combat damage to a player, that player exiles the top four cards of their library. If two or more of those cards have the same name, repeat this process.";

/// Scalpelexis ataca P1 sem bloqueio; o grimório de P1 é `library` (topo
/// primeiro). Devolve quantos cards de P1 foram para o exílio.
fn scalpelexis(library: &[&str]) -> usize {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P1, library);
    let beast = s
        .add_creature_from_oracle(P0, "Scalpelexis", 1, 5, SCALPELEXIS)
        .with_subtypes(vec!["Beast"])
        .id();
    let mut runner = s.build();
    {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&beast).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(beast, AttackTarget::Player(P1))])
        .expect("Scalpelexis ataca");
    for _ in 0..60 {
        let st = runner.state();
        if matches!(st.phase, Phase::EndCombat | Phase::PostCombatMain) && st.stack.is_empty() {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .first()
                .cloned()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("responde");
    }
    assert_eq!(
        life(&runner, P1),
        19,
        "Scalpelexis causa 1 de dano de combate"
    );
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.owner == P1 && o.zone == Zone::Exile)
        .count()
}

/// CR 201.2 + CR 608.2c: dois "Ilha" entre os quatro primeiros repetem o
/// processo; os quatro seguintes têm nomes distintos e encerram o laço.
#[test]
fn scalpelexis_repeats_while_two_exiled_cards_share_a_name() {
    assert_eq!(
        scalpelexis(&["Ilha", "Ilha", "Pedra", "Rio", "Sol", "Lua", "Mar", "Céu", "Fim", "Fim"]),
        8
    );
}

/// Controle: quatro nomes distintos no topo — exila só quatro.
#[test]
fn scalpelexis_stops_when_the_exiled_names_are_distinct() {
    assert_eq!(
        scalpelexis(&["Ilha", "Pedra", "Rio", "Sol", "Lua", "Lua", "Mar", "Céu"]),
        4
    );
}

// ---------------------------------------------------------------------------
// Mighty Servant of Leuk-o — {3} Artifact — Vehicle 6/6
// Trample / Ward—Discard a card.
// Whenever this Vehicle becomes crewed for the first time each turn, if it was
// crewed by exactly two creatures, it gains "Whenever this creature deals
// combat damage to a player, draw two cards" until end of turn.
// Crew 4
// ---------------------------------------------------------------------------

const MIGHTY_SERVANT: &str = "Trample\nWard—Discard a card.\nWhenever this Vehicle becomes crewed for the first time each turn, if it was crewed by exactly two creatures, it gains \"Whenever this creature deals combat damage to a player, draw two cards\" until end of turn.\nCrew 4";

/// Tripula o Mighty Servant com os criaturas de `crew_powers`, ataca P1 sem
/// bloqueio e devolve quantos cards P0 comprou durante o combate.
fn mighty_servant(crew_powers: &[i32]) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["C1", "C2", "C3"]);
    let servant = s
        .add_creature(P0, "Mighty Servant of Leuk-o", 6, 6)
        .as_artifact()
        .with_subtypes(vec!["Vehicle"])
        .from_oracle_text(MIGHTY_SERVANT)
        .id();
    let crew: Vec<ObjectId> = crew_powers
        .iter()
        .enumerate()
        .map(|(i, &p)| s.add_creature(P0, &format!("Tripulante {i}"), p, p).id())
        .collect();
    let mut runner = s.build();
    runner
        .act(GameAction::CrewVehicle {
            vehicle_id: servant,
            creature_ids: vec![],
        })
        .expect("abre a tripulação");
    runner
        .act(GameAction::CrewVehicle {
            vehicle_id: servant,
            creature_ids: crew,
        })
        .expect("paga a tripulação");
    runner.advance_until_stack_empty();
    let hand_before = hand_size(&runner, P0);
    runner.advance_to_combat();
    let mut declared = false;
    for _ in 0..80 {
        let st = runner.state();
        if declared
            && matches!(st.phase, Phase::EndCombat | Phase::PostCombatMain)
            && st.stack.is_empty()
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => {
                declared = true;
                GameAction::DeclareAttackers {
                    attacks: vec![(servant, engine::game::combat::AttackTarget::Player(P1))],
                    bands: vec![],
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    assert_eq!(
        life(&runner, P1),
        14,
        "o Vehicle causa 6 de dano de combate"
    );
    hand_size(&runner, P0) - hand_before
}

/// CR 702.122c + CR 603.4: dois 2/2 tripularam (exatamente duas criaturas), o
/// Vehicle ganha o gatilho e P0 compra dois cards pelo dano de combate.
#[test]
fn mighty_servant_crewed_by_exactly_two_draws_two_on_combat_damage() {
    assert_eq!(mighty_servant(&[2, 2]), 2);
}

/// Controle: um 4/4 sozinho tripulou — não ganha o gatilho, não compra.
#[test]
fn mighty_servant_crewed_by_one_creature_draws_nothing() {
    assert_eq!(mighty_servant(&[4]), 0);
}

// ---------------------------------------------------------------------------
// Hypergenesis — Sorcery (sem custo de mana)
// Suspend 3—{1}{G}{G}
// Starting with you, each player may put an artifact, creature, enchantment,
// or land card from their hand onto the battlefield. Repeat this process until
// no one puts a card onto the battlefield.
// ---------------------------------------------------------------------------

const HYPERGENESIS: &str = "Suspend 3—{1}{G}{G}\nStarting with you, each player may put an artifact, creature, enchantment, or land card from their hand onto the battlefield. Repeat this process until no one puts a card onto the battlefield.";

/// P0 tem dois "Urso" na mão e P1 uma "Ilha". P1 sempre aceita; P0 aceita se
/// `p0_accepts`. Devolve (Ursos de P0 no campo, Ilha de P1 no campo).
fn hypergenesis(p0_accepts: bool) -> (usize, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Hypergenesis", false, HYPERGENESIS)
        .with_mana_cost(free())
        .id();
    let bears: Vec<ObjectId> = (0..2)
        .map(|_| s.add_creature_to_hand(P0, "Urso", 2, 2).id())
        .collect();
    let island = s.add_land_to_hand(P1, "Ilha").id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "Hypergenesis é conjurada");
    for _ in 0..80 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { player, .. } => GameAction::DecideOptionalEffect {
                accept: *player == P1 || p0_accepts,
            },
            WaitingFor::EffectZoneChoice { cards, .. } => GameAction::SelectCards {
                cards: cards.iter().take(1).copied().collect(),
            },
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let on_battlefield = |id: &ObjectId| runner.state().battlefield.contains(id);
    (
        bears.iter().filter(|id| on_battlefield(id)).count(),
        on_battlefield(&island),
    )
}

/// CR 608.2c: enquanto alguém baixa um card, a rodada se repete — os dois Ursos
/// (um por rodada) e a Ilha entram.
#[test]
fn hypergenesis_repeats_while_someone_puts_a_card() {
    assert_eq!(hypergenesis(true), (2, true));
}

/// Controle: P0 recusa sempre; P1 baixa a Ilha na primeira rodada e a segunda
/// rodada, sem ninguém baixando, encerra o processo.
#[test]
fn hypergenesis_stops_when_no_one_puts_a_card() {
    assert_eq!(hypergenesis(false), (0, true));
}

// ---------------------------------------------------------------------------
// Chancellor of the Tangle — "You may reveal this card from your opening hand.
// If you do, at the beginning of your first main phase of the game, add {G}."
// ---------------------------------------------------------------------------

const CHANCELLOR_OF_THE_TANGLE: &str = "You may reveal this card from your opening hand. If you do, at the beginning of your first main phase of the game, add {G}.\nReach, vigilance";

/// P0 começa o jogo com a Chancellor e seis Florestas como grimório inteiro
/// (todas vão para a mão inicial), mantém a mão e aceita ou recusa revelar.
/// Devolve o {G} no reservatório de P0 com a pilha vazia na primeira fase
/// principal do jogo.
fn chancellor_of_the_tangle(reveal: bool) -> usize {
    let mut s = GameScenario::new();
    s.add_creature_to_library_top(P0, "Chancellor of the Tangle", 6, 7)
        .from_oracle_text_with_keywords(&["Reach", "Vigilance"], CHANCELLOR_OF_THE_TANGLE);
    for _ in 0..6 {
        s.add_land_to_library_top(P0, "Floresta");
    }
    for _ in 0..8 {
        s.add_land_to_library_top(P1, "Ilha");
    }
    let mut runner = s.build();
    let result = engine::game::start_game_with_starting_player(runner.state_mut(), P0);
    runner.state_mut().waiting_for = result.waiting_for;
    let mut revealed = false;
    for _ in 0..80 {
        let st = runner.state();
        if st.turn_number == 1
            && st.phase == Phase::PreCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::MulliganDecision { .. } => GameAction::MulliganDecision {
                choice: engine::types::actions::MulliganChoice::Keep,
            },
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(*player, P0, "só a dona da Chancellor decide revelar");
                revealed = true;
                GameAction::DecideOptionalEffect { accept: reveal }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    assert!(revealed, "a revelação da mão inicial tem que ser oferecida");
    assert_eq!((st.turn_number, st.phase), (1, Phase::PreCombatMain));
    st.players[0].mana_pool.count_color(ManaType::Green)
}

/// CR 505.1a + CR 603.7a: revelada, a Chancellor dá {G} no começo da primeira
/// fase principal de P0.
#[test]
fn chancellor_of_the_tangle_revealed_adds_green_in_first_main_phase() {
    assert_eq!(chancellor_of_the_tangle(true), 1);
}

/// Controle: sem revelar, nenhum mana aparece.
#[test]
fn chancellor_of_the_tangle_kept_hidden_adds_nothing() {
    assert_eq!(chancellor_of_the_tangle(false), 0);
}

// ---------------------------------------------------------------------------
// Repeated Reverberation — "When you next cast an instant spell, cast a
// sorcery spell, or activate a loyalty ability this turn, copy that spell or
// ability twice. You may choose new targets for the copies."
// ---------------------------------------------------------------------------

const REPEATED_REVERBERATION: &str = "When you next cast an instant spell, cast a sorcery spell, or activate a loyalty ability this turn, copy that spell or ability twice. You may choose new targets for the copies.";

/// P0 conjura (ou não) a Repeated Reverberation e depois uma instantânea de
/// 1 de dano em P1. Devolve a vida de P1 com a pilha vazia.
fn repeated_reverberation(first: bool) -> i32 {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let reverb = s
        .add_spell_to_hand_from_oracle(P0, "Repeated Reverberation", true, REPEATED_REVERBERATION)
        .with_mana_cost(free())
        .id();
    let shock = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Faísca",
            true,
            "Faísca deals 1 damage to target player.",
        )
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if first {
        assert!(try_cast(&mut runner, reverb), "conjura a Reverberation");
        resolve_stack(&mut runner);
    }
    assert!(try_cast(&mut runner, shock), "conjura a Faísca");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    life(&runner, P1)
}

/// CR 603.7 + CR 707.10: a próxima instantânea é copiada duas vezes — três
/// pontos de dano em P1.
#[test]
fn repeated_reverberation_copies_the_next_instant_twice() {
    assert_eq!(repeated_reverberation(true), 17);
}

/// Controle: sem a Reverberation, só o dano da instantânea original.
#[test]
fn repeated_reverberation_control_single_instant() {
    assert_eq!(repeated_reverberation(false), 19);
}

// ---------------------------------------------------------------------------
// Takeno, Samurai General — "Each other Samurai creature you control gets
// +1/+1 for each point of bushido it has." (CR 702.45a)
// ---------------------------------------------------------------------------

const TAKENO: &str = "Bushido 2 (Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.)\nEach other Samurai creature you control gets +1/+1 for each point of bushido it has.";

/// P0 controla (ou não) Takeno, um Samurai com bushido 1 e bushido 2, um
/// Samurai sem bushido e um não-Samurai com bushido 3, todos 2/2. Devolve o
/// poder de cada um, nessa ordem.
fn takeno(with_takeno: bool) -> (i32, i32, i32) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    if with_takeno {
        s.add_creature(P0, "Takeno, Samurai General", 3, 3)
            .with_subtypes(vec!["Human", "Samurai"])
            .from_oracle_text_with_keywords(&["Bushido"], TAKENO);
    }
    let samurai = s
        .add_creature(P0, "Samurai Duplo", 2, 2)
        .with_subtypes(vec!["Human", "Samurai"])
        .with_keyword(Keyword::Bushido(1))
        .with_keyword(Keyword::Bushido(2))
        .id();
    let plain = s
        .add_creature(P0, "Samurai Simples", 2, 2)
        .with_subtypes(vec!["Human", "Samurai"])
        .id();
    let other = s
        .add_creature(P0, "Ninja", 2, 2)
        .with_subtypes(vec!["Human", "Ninja"])
        .with_keyword(Keyword::Bushido(3))
        .id();
    let mut runner = s.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let power = |id: ObjectId| runner.state().objects[&id].power.unwrap_or(0);
    (power(samurai), power(plain), power(other))
}

/// CR 702.45a: o Samurai com bushido 1 e bushido 2 ganha +3/+3; o Samurai sem
/// bushido e o Ninja (não Samurai) ficam como estão.
#[test]
fn takeno_boosts_each_other_samurai_by_its_bushido_points() {
    assert_eq!(takeno(true), (5, 2, 2));
}

/// Controle: sem Takeno ninguém cresce.
#[test]
fn takeno_absent_leaves_the_samurai_alone() {
    assert_eq!(takeno(false), (2, 2, 2));
}

// ---------------------------------------------------------------------------
// Goliath Hatchery — "Corrupted — At the beginning of your upkeep, if an
// opponent has three or more poison counters, choose a creature you control,
// then draw cards equal to its total toxic value." (CR 702.164b)
// ---------------------------------------------------------------------------

const GOLIATH_HATCHERY: &str = "When this enchantment enters, create two 3/3 green Phyrexian Beast creature tokens with toxic 1. (Players dealt combat damage by them also get a poison counter.)\nCorrupted — At the beginning of your upkeep, if an opponent has three or more poison counters, choose a creature you control, then draw cards equal to its total toxic value.";

/// P0 controla Goliath Hatchery e uma única criatura com toxic 1 e toxic 2;
/// P1 tem `poison` marcadores de veneno. Devolve quantos cards P0 comprou
/// entre o começo do turno e o fim da manutenção (a compra do turno inclusa,
/// se já aconteceu).
fn goliath_hatchery(poison: u32) -> usize {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::Untap);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5", "A6"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.add_enchantment_from_oracle(P0, "Goliath Hatchery", GOLIATH_HATCHERY);
    s.add_creature(P0, "Fera Tóxica", 3, 3)
        .with_keyword(Keyword::Toxic(1))
        .with_keyword(Keyword::Toxic(2));
    let mut runner = s.build();
    runner.state_mut().players[1].poison_counters = poison;
    let before = hand_size(&runner, P0);
    runner.pass_both_players();
    for _ in 0..40 {
        let st = runner.state();
        if st.phase != Phase::Upkeep && st.phase != Phase::Untap {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let pick = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
    hand_size(&runner, P0) - before
}

/// CR 702.164b: com o oponente em 3 venenos, compra o valor total de toxic da
/// criatura escolhida (1 + 2 = 3) além do que o controle compra.
#[test]
fn goliath_hatchery_draws_the_chosen_creatures_total_toxic_value() {
    assert_eq!(goliath_hatchery(3), goliath_hatchery(2) + 3);
}

/// Controle: com 2 venenos o gatilho não compra nada (no máximo a compra do
/// turno).
#[test]
fn goliath_hatchery_without_corrupted_draws_nothing() {
    assert!(goliath_hatchery(2) <= 1);
}

// ---------------------------------------------------------------------------
// Welcome to the Fold — "Gain control of target creature if its toughness is
// 2 or less. If this spell's madness cost was paid, instead gain control of
// that creature if its toughness is X or less." (CR 702.35a + CR 608.2c)
// ---------------------------------------------------------------------------

const WELCOME_TO_THE_FOLD: &str = "Madness {X}{U}{U} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)\nGain control of target creature if its toughness is 2 or less. If this spell's madness cost was paid, instead gain control of that creature if its toughness is X or less.";

/// P1 tem uma criatura de resistência `toughness`. P0 conjura Welcome to the
/// Fold: com `madness = Some(x)` descarta a carta e conjura pela loucura com
/// X = x; com `None`, conjura do jeito normal ({2}{U}{U}). Devolve quem
/// controla a criatura no fim.
fn welcome_to_the_fold(toughness: i32, madness: Option<u32>) -> PlayerId {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let victim = s.add_creature(P1, "Alvo", 1, toughness).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Welcome to the Fold", false, WELCOME_TO_THE_FOLD)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                engine::types::mana::ManaCostShard::Blue,
                engine::types::mana::ManaCostShard::Blue,
            ],
            generic: 2,
        })
        .id();
    let discard = s
        .add_spell_to_hand_from_oracle(P0, "Descarte", false, "Discard a card.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let generic = madness.unwrap_or(2) as usize;
    let mut mana = vec![ManaType::Blue, ManaType::Blue];
    mana.extend(std::iter::repeat_n(ManaType::Colorless, generic));
    give_mana(&mut runner, 0, &mana);
    if madness.is_some() {
        assert!(try_cast(&mut runner, discard), "conjura o descarte");
    } else {
        assert!(try_cast(&mut runner, spell), "conjura do jeito normal");
    }
    for _ in 0..60 {
        let st = runner.state();
        let settled = st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
            && st.objects[&spell].zone == Zone::Graveyard;
        if settled {
            break;
        }
        let actions = engine::ai_support::legal_actions(st);
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::CastSpellAsMadness { .. }))
            .or_else(|| {
                actions.iter().find(|a| {
                    matches!(a, GameAction::ChooseX { value } if Some(*value) == madness)
                })
            })
            .or_else(|| {
                actions.iter().find(|a| {
                    matches!(a, GameAction::ChooseTarget { target: Some(engine::types::ability::TargetRef::Object(id)) } if *id == victim)
                })
            })
            .cloned();
        let next = match pick {
            Some(action) => action,
            None if matches!(st.waiting_for, WaitingFor::Priority { .. }) => {
                GameAction::PassPriority
            }
            None => actions.first().cloned().expect("uma resposta legal"),
        };
        runner.act(next).expect("responde");
    }
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    runner.state().objects[&victim].controller
}

/// CR 702.35a + CR 608.2c: pela loucura com X = 3, toma a criatura de
/// resistência 3 (a condição da raiz não barra o ramo da loucura).
#[test]
fn welcome_to_the_fold_madness_takes_a_creature_with_toughness_x() {
    assert_eq!(welcome_to_the_fold(3, Some(3)), P0);
}

/// Pela loucura com X = 1, a criatura de resistência 2 fica com P1: o
/// "instead" substitui a condição de base.
#[test]
fn welcome_to_the_fold_madness_x_below_two_ignores_the_base_toughness() {
    assert_eq!(welcome_to_the_fold(2, Some(1)), P1);
}

/// Conjurada do jeito normal: resistência 2 toma, resistência 3 não.
#[test]
fn welcome_to_the_fold_hard_cast_takes_only_toughness_two_or_less() {
    assert_eq!(welcome_to_the_fold(2, None), P0);
    assert_eq!(welcome_to_the_fold(3, None), P1);
}

// ---------------------------------------------------------------------------
// Tithe — "Search your library for a Plains card. If target opponent controls
// more lands than you, you may search your library for an additional Plains
// card. Reveal those cards, put them into your hand, then shuffle."
// (CR 701.23a + CR 115.1)
// ---------------------------------------------------------------------------

const TITHE: &str = "Search your library for a Plains card. If target opponent controls more lands than you, you may search your library for an additional Plains card. Reveal those cards, put them into your hand, then shuffle.";

/// P0 tem 1 terreno; P1 tem `opponent_lands`. O grimório de P0 tem três
/// Plains e duas Ilhas. P0 conjura Tithe mirando P1 e aceita a segunda busca.
/// Devolve (Plains na mão de P0, Ilhas na mão de P0).
fn tithe(opponent_lands: usize) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_land(P0, "Terreno de P0");
    for i in 0..opponent_lands {
        s.add_land(P1, &format!("Terreno de P1 {i}"));
    }
    let mut plains = Vec::new();
    for i in 0..3 {
        plains.push(
            s.add_land_to_library_top(P0, &format!("Plains {i}"))
                .with_subtypes(vec!["Plains"])
                .id(),
        );
        if i < 2 {
            s.add_land_to_library_top(P0, &format!("Island {i}"))
                .with_subtypes(vec!["Island"]);
        }
    }
    let plains_ids: Vec<String> = plains.iter().map(|id| format!("{id:?}")).collect();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Tithe", true, TITHE)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Tithe");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                // Aceita a busca opcional e escolhe um Plains quando há escolha.
                let wanted = actions.iter().find(|a| {
                    matches!(a, GameAction::DecideOptionalEffect { accept: true })
                        || plains_ids
                            .iter()
                            .any(|id| format!("{a:?}").contains(id.as_str()))
                });
                wanted.or(actions.first()).cloned().expect("uma ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let hand = &runner.state().players[0].hand;
    let named = |prefix: &str| {
        hand.iter()
            .filter(|id| runner.state().objects[*id].name.starts_with(prefix))
            .count()
    };
    (named("Plains"), named("Island"))
}

/// CR 701.23a + CR 115.1: o oponente-alvo tem mais terrenos — duas buscas, dois
/// Plains na mão.
#[test]
fn tithe_searches_twice_when_the_target_opponent_has_more_lands() {
    assert_eq!(tithe(3), (2, 0));
}

/// Controle: com terrenos empatados, só a primeira busca.
#[test]
fn tithe_searches_once_when_the_target_opponent_has_no_more_lands() {
    assert_eq!(tithe(1), (1, 0));
}

// ---------------------------------------------------------------------------
// Horn of Deafening — "{2}, {T}: Prevent all combat damage that would be dealt
// by target creature this turn."
// ---------------------------------------------------------------------------

const HORN_OF_DEAFENING: &str =
    "{2}, {T}: Prevent all combat damage that would be dealt by target creature this turn.";

/// P0 tem o Horn e um 3/3 com golpe duplo. Se `activate`, ativa o Horn na
/// fase principal mirando o 3/3; depois ataca P1 sem bloqueio. Devolve a vida
/// de P1 ao fim do combate.
fn horn_of_deafening(activate: bool) -> i32 {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let horn = s
        .add_artifact_from_oracle(P0, "Horn of Deafening", HORN_OF_DEAFENING)
        .id();
    let striker = s.add_creature(P0, "Duelista", 3, 3).double_strike().id();
    let mut runner = s.build();
    if activate {
        give_mana(&mut runner, 0, &[ManaType::Colorless, ManaType::Colorless]);
        runner
            .act(GameAction::ActivateAbility {
                source_id: horn,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("ativa o Horn");
        for _ in 0..20 {
            match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => {
                    runner
                        .act(GameAction::ChooseTarget {
                            target: Some(TargetRef::Object(striker)),
                        })
                        .expect("mira o Duelista");
                }
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => {
                    runner.act(GameAction::PassPriority).expect("passa");
                }
                other => panic!("espera inesperada: {other:?}"),
            }
        }
        assert!(
            runner.state().objects[&horn].tapped,
            "o Horn foi virado para pagar o custo"
        );
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(striker, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..16 {
        let st = runner.state();
        if st.phase == Phase::EndCombat || st.phase == Phase::PostCombatMain {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueio");
            }
            _ => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
        }
    }
    life(&runner, P1)
}

/// CR 615.1a + CR 609.7: o escudo vale o turno todo para a criatura alvo, então
/// os dois danos do golpe duplo (CR 702.4b) são prevenidos, não só o primeiro.
#[test]
fn horn_of_deafening_prevents_every_combat_damage_of_the_target() {
    assert_eq!(horn_of_deafening(true), 20);
}

/// Controle: sem ativar o Horn, o golpe duplo causa 3 + 3.
#[test]
fn horn_of_deafening_unused_lets_the_double_strike_through() {
    assert_eq!(horn_of_deafening(false), 14);
}

// ---------------------------------------------------------------------------
// Estado no início do turno (CR 500.1 + CR 502.3): Power Surge, Mindstorm
// Crown, Sengir, the Dark Baron e Knights of the Black Rose leem o valor de
// quando o turno começou, antes da etapa de desvirar.
// ---------------------------------------------------------------------------

const POWER_SURGE: &str = "At the beginning of each player's upkeep, this enchantment deals X damage to that player, where X is the number of untapped lands they controlled at the beginning of this turn.";

const MINDSTORM_CROWN: &str = "At the beginning of your upkeep, draw a card if you had no cards in hand at the beginning of this turn. If you had a card in hand, this artifact deals 1 damage to you.";

const SENGIR_THE_DARK_BARON: &str = "Flying\nWhenever another creature dies, put two +1/+1 counters on Sengir.\nWhenever another player loses the game, you gain life equal to that player's life total as the turn began.\nPartner";

const KNIGHTS_OF_THE_BLACK_ROSE: &str = "When this creature enters, you become the monarch.\nWhenever an opponent becomes the monarch, if you were the monarch as the turn began, that player loses 2 life and you gain 2 life.";

/// Passa do fim do turno de P0 até o fim da manutenção de P1, respondendo
/// cada pedido com a primeira ação legal.
fn advance_through_next_upkeep(runner: &mut GameRunner) {
    runner.advance_to_phase_collecting_events(Phase::Upkeep);
    for _ in 0..60 {
        let st = runner.state();
        if st.phase != Phase::Upkeep && st.phase != Phase::Untap {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let pick = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
}

/// P0 tem Power Surge; P1 tem três Montanhas, das quais `tapped` ficam viradas
/// no fim do turno de P0. Devolve a vida de P1 depois da manutenção dele.
fn power_surge(tapped: usize) -> i32 {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.add_enchantment_from_oracle(P0, "Power Surge", POWER_SURGE);
    let lands: Vec<ObjectId> = (0..3)
        .map(|_| s.add_basic_land(P1, ManaColor::Red))
        .collect();
    let mut runner = s.build();
    for id in lands.iter().take(tapped) {
        runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
    }
    advance_through_next_upkeep(&mut runner);
    assert!(
        lands.iter().all(|id| !runner.state().objects[id].tapped),
        "a etapa de desvirar de P1 desvirou as três"
    );
    life(&runner, P1)
}

/// CR 502.3: P1 tinha 2 terrenos desvirados quando o turno começou; o dano é 2,
/// não os 3 desvirados na manutenção.
#[test]
fn power_surge_counts_the_lands_untapped_as_the_turn_began() {
    assert_eq!(power_surge(1), 18);
}

/// Controle: com os três virados no começo do turno, não há dano.
#[test]
fn power_surge_with_every_land_tapped_deals_nothing() {
    assert_eq!(power_surge(3), 20);
}

/// P1 tem Mindstorm Crown e `in_hand` cards na mão no fim do turno de P0.
/// Devolve (mão de P1, vida de P1) depois da manutenção dele.
fn mindstorm_crown(in_hand: usize) -> (usize, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.add_artifact_from_oracle(P1, "Mindstorm Crown", MINDSTORM_CROWN);
    for i in 0..in_hand {
        s.add_card_to_hand(P1, &format!("Carta {i}"));
    }
    let mut runner = s.build();
    advance_through_next_upkeep(&mut runner);
    (hand_size(&runner, P1), life(&runner, P1))
}

/// CR 402.1: sem cards na mão no começo do turno, compra um e não sofre dano.
#[test]
fn mindstorm_crown_draws_when_the_hand_was_empty_as_the_turn_began() {
    assert_eq!(mindstorm_crown(0), (1, 20));
}

/// Controle: com um card na mão, não compra e sofre 1 de dano.
#[test]
fn mindstorm_crown_with_a_card_in_hand_deals_one_damage() {
    assert_eq!(mindstorm_crown(1), (1, 19));
}

/// Três jogadores; P0 tem Sengir. P2 começa o turno de P1 com `life` de vida e
/// perde toda ela na manutenção de P1. Devolve a vida de P0.
fn sengir_the_dark_baron(start_life: i32) -> i32 {
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.with_life(PlayerId(2), start_life);
    s.add_creature_from_oracle(P0, "Sengir, the Dark Baron", 4, 4, SENGIR_THE_DARK_BARON);
    let mut runner = s.build();
    runner.advance_to_phase_collecting_events(Phase::Upkeep);
    // CR 104.3b + CR 704.5a: P2 cai a 0 de vida no meio do turno.
    runner.state_mut().players[2].life = 0;
    for _ in 0..60 {
        let st = runner.state();
        if st.players[2].is_eliminated && st.stack.is_empty() {
            if let WaitingFor::Priority { .. } = st.waiting_for {
                break;
            }
        }
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let pick = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
    assert!(runner.state().players[2].is_eliminated, "P2 perdeu o jogo");
    life(&runner, P0)
}

/// CR 500.1: P0 ganha a vida que P2 tinha quando o turno começou (6), não a
/// vida dele ao perder (0).
#[test]
fn sengir_gains_the_life_the_loser_had_as_the_turn_began() {
    assert_eq!(sengir_the_dark_baron(6), 26);
}

/// Controle: com 9 de vida no começo do turno, ganha 9.
#[test]
fn sengir_gain_follows_the_losers_turn_start_life() {
    assert_eq!(sengir_the_dark_baron(9), 29);
}

/// P0 tem Knights of the Black Rose. Se `monarch_at_start`, P0 é o monarca
/// quando o turno de P1 começa; na manutenção de P1, um encantamento dele o
/// torna o monarca.
/// Devolve (vida de P0, vida de P1).
fn knights_of_the_black_rose(monarch_at_start: bool) -> (i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.add_creature_from_oracle(
        P0,
        "Knights of the Black Rose",
        4,
        4,
        KNIGHTS_OF_THE_BLACK_ROSE,
    );
    // CR 725.3: P1 passa a ser o monarca na própria manutenção.
    s.add_enchantment_from_oracle(
        P1,
        "Coroa Usurpada",
        "At the beginning of your upkeep, you become the monarch.",
    );
    let mut runner = s.build();
    runner.state_mut().monarch = monarch_at_start.then_some(P0);
    runner.advance_to_phase_collecting_events(Phase::Upkeep);
    for _ in 0..60 {
        let st = runner.state();
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let pick = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
    assert_eq!(runner.state().monarch, Some(P1));
    (life(&runner, P0), life(&runner, P1))
}

/// CR 725.1 + CR 603.4: P0 era o monarca quando o turno começou; P1 perde 2 e
/// P0 ganha 2.
#[test]
fn knights_of_the_black_rose_drains_when_you_were_the_monarch_as_the_turn_began() {
    assert_eq!(knights_of_the_black_rose(true), (22, 18));
}

/// Controle: sem ser o monarca no começo do turno, nada acontece.
#[test]
fn knights_of_the_black_rose_does_nothing_when_you_were_not_the_monarch() {
    assert_eq!(knights_of_the_black_rose(false), (20, 20));
}

// ---------------------------------------------------------------------------
// Might Makes Right — "At the beginning of combat on your turn, if you control
// each creature on the battlefield with the greatest power, gain control of
// target creature an opponent controls until end of turn. Untap that creature.
// It gains haste until end of turn." (CR 109.4 + CR 603.4)
// ---------------------------------------------------------------------------

const MIGHT_MAKES_RIGHT: &str = "At the beginning of combat on your turn, if you control each creature on the battlefield with the greatest power, gain control of target creature an opponent controls until end of turn. Untap that creature. It gains haste until end of turn.";

/// P0 tem Might Makes Right e um 5/5; P1 tem um 2/2 virado (o alvo) e um rival
/// de poder `rival_power`. Devolve (controlador do 2/2, se está desvirado, se
/// tem ímpeto) depois do gatilho do começo do combate de P0.
fn might_makes_right(rival_power: i32) -> (PlayerId, bool, bool) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Might Makes Right", MIGHT_MAKES_RIGHT);
    s.add_creature(P0, "Brutamontes", 5, 5);
    let target = s.add_creature(P1, "Alvo", 2, 2).id();
    s.add_creature(P1, "Rival", rival_power, rival_power);
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&target)
        .expect("alvo existe")
        .tapped = true;
    runner.advance_to_phase(Phase::BeginCombat);
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(target)),
                    })
                    .expect("o 2/2 de P1 é alvo legal");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => break,
        }
    }
    let alvo = &runner.state().objects[&target];
    (
        alvo.controller,
        !alvo.tapped,
        alvo.has_keyword(&Keyword::Haste),
    )
}

/// CR 109.4: o 5/5 de P0 é a única criatura de maior poder; P0 toma o 2/2,
/// que desvira e ganha ímpeto.
#[test]
fn might_makes_right_steals_when_you_control_every_greatest_power_creature() {
    assert_eq!(might_makes_right(3), (P0, true, true));
}

/// Controle: o rival empata no maior poder (5), então P0 não controla cada
/// criatura de maior poder e nada acontece.
#[test]
fn might_makes_right_does_nothing_when_an_opponent_ties_for_greatest_power() {
    assert_eq!(might_makes_right(5), (P1, false, false));
}

// ---------------------------------------------------------------------------
// Jared Carthalion, True Heir — "When Jared Carthalion enters, target opponent
// becomes the monarch. You can't become the monarch this turn." (CR 725.1 +
// CR 101.2)
// ---------------------------------------------------------------------------

const JARED_CARTHALION: &str = "When Jared Carthalion enters, target opponent becomes the monarch. You can't become the monarch this turn.\nIf damage would be dealt to Jared Carthalion while you're the monarch, prevent that damage and put that many +1/+1 counters on it.";

/// Resolve tudo o que estiver na pilha, escolhendo P1 quando um alvo de
/// jogador for pedido.
fn settle_choosing_p1(runner: &mut GameRunner) {
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Player(P1)),
                    })
                    .expect("P1 é alvo legal");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => break,
        }
    }
}

/// P0 conjura Jared (se `with_jared`) e depois uma feitiçaria "You become the
/// monarch.". Devolve o monarca no fim.
fn jared_carthalion(with_jared: bool) -> Option<PlayerId> {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let jared = s
        .add_creature_to_hand_from_oracle(P0, "Jared Carthalion", 3, 3, JARED_CARTHALION)
        .with_mana_cost(free())
        .id();
    let crown = s
        .add_spell_to_hand_from_oracle(P0, "Coroação", false, "You become the monarch.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if with_jared {
        assert!(try_cast(&mut runner, jared), "conjura Jared");
        settle_choosing_p1(&mut runner);
        assert_eq!(runner.state().objects[&jared].zone, Zone::Battlefield);
        assert_eq!(
            runner.state().monarch,
            Some(P1),
            "o oponente alvo vira monarca"
        );
    }
    assert!(try_cast(&mut runner, crown), "conjura a coroação");
    settle_choosing_p1(&mut runner);
    runner.state().monarch
}

/// CR 101.2: depois do Jared, P0 não pode virar monarca neste turno; P1 segue
/// monarca.
#[test]
fn jared_carthalion_keeps_you_from_becoming_the_monarch_this_turn() {
    assert_eq!(jared_carthalion(true), Some(P1));
}

/// Controle: sem Jared, a feitiçaria faz de P0 o monarca.
#[test]
fn jared_carthalion_absent_lets_you_become_the_monarch() {
    assert_eq!(jared_carthalion(false), Some(P0));
}

// ---------------------------------------------------------------------------
// Ephara, God of the Polis
// ---------------------------------------------------------------------------

const EPHARA_GOD_OF_THE_POLIS: &str = "Indestructible\nAs long as your devotion to white and blue is less than seven, Ephara isn't a creature.\nAt the beginning of each upkeep, if you had another creature enter the battlefield under your control last turn, draw a card.";

/// P0 tem Ephara; se `cast`, conjura uma criatura no seu turno. Devolve a mão
/// de P0 depois da manutenção de P1 e depois da manutenção seguinte de P0.
fn ephara_god_of_the_polis(cast: bool) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.add_creature_from_oracle(
        P0,
        "Ephara, God of the Polis",
        6,
        5,
        EPHARA_GOD_OF_THE_POLIS,
    );
    let soldier = cast.then(|| {
        s.add_creature_to_hand(P0, "Soldado", 1, 1)
            .with_mana_cost(free())
            .id()
    });
    let mut runner = s.build();
    if let Some(soldier) = soldier {
        assert!(try_cast(&mut runner, soldier), "conjura o Soldado");
        runner.resolve_top();
        assert_eq!(runner.state().objects[&soldier].zone, Zone::Battlefield);
    }
    advance_through_next_upkeep(&mut runner);
    let after_their_upkeep = hand_size(&runner, P0);
    // Passa prioridade pelo resto do turno de P1 (sem atalhos de fase).
    for _ in 0..40 {
        if runner.state().phase == Phase::End {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    advance_through_next_upkeep(&mut runner);
    (after_their_upkeep, hand_size(&runner, P0))
}

/// CR 500.1: a criatura entrou no turno de P0, então na manutenção de P1 o
/// turno passado teve a entrada e P0 compra; na manutenção seguinte de P0 o
/// turno passado (o de P1) não teve entrada e ele não compra de novo.
#[test]
fn ephara_draws_at_the_upkeep_after_a_creature_entered() {
    assert_eq!(ephara_god_of_the_polis(true), (1, 1));
}

/// Controle: sem criatura entrando, Ephara não compra.
#[test]
fn ephara_without_an_entering_creature_draws_nothing() {
    assert_eq!(ephara_god_of_the_polis(false), (0, 0));
}

// ---------------------------------------------------------------------------
// Tomik, Distinguished Advokist
// ---------------------------------------------------------------------------

const TOMIK_DISTINGUISHED_ADVOKIST: &str = "Flying\nLands on the battlefield and land cards in graveyards can't be the targets of spells or abilities your opponents control.\nYour opponents can't play land cards from graveyards.";
const CRUCIBLE_OF_WORLDS: &str = "You may play lands from your graveyard.";

/// P0 tem Crucible of Worlds e uma Floresta no cemitério, no turno dele; P1
/// tem Tomik se `with_tomik`. Devolve se P0 conseguiu jogar a Floresta.
fn tomik_distinguished_advokist(with_tomik: bool) -> bool {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    if with_tomik {
        s.add_creature_from_oracle(P1, "Tomik", 2, 3, TOMIK_DISTINGUISHED_ADVOKIST);
    }
    s.add_artifact_from_oracle(P0, "Crucible of Worlds", CRUCIBLE_OF_WORLDS);
    let forest = s.add_land_to_graveyard(P0, "Forest").id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&forest].card_id;
    let played = runner
        .act(GameAction::PlayLand {
            object_id: forest,
            card_id,
        })
        .is_ok();
    played && runner.state().objects[&forest].zone == Zone::Battlefield
}

/// CR 305.1 + CR 101.2: com Tomik, o oponente não joga terreno do cemitério
/// mesmo com permissão.
#[test]
fn tomik_stops_opponents_playing_lands_from_graveyards() {
    assert!(!tomik_distinguished_advokist(true));
}

/// Controle: sem Tomik, o Crucible deixa P0 jogar a Floresta do cemitério.
#[test]
fn tomik_absent_lets_crucible_play_a_graveyard_land() {
    assert!(tomik_distinguished_advokist(false));
}

// ---------------------------------------------------------------------------
// General Tazri
// ---------------------------------------------------------------------------

const GENERAL_TAZRI: &str = "{W}{U}{B}{R}{G}: Ally creatures you control get +X/+X until end of turn, where X is the number of colors among those creatures.";

/// P0 tem General Tazri (branca) e um Aliado de cada cor em `ally_colors`,
/// mais um Urso verde que não é Aliado. Ativa a Tazri e devolve
/// (poder da Tazri, poder do Urso).
fn general_tazri(ally_colors: &[engine::types::mana::ManaColor]) -> (i32, i32) {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let tazri = s
        .add_creature_from_oracle(P0, "General Tazri", 3, 4, GENERAL_TAZRI)
        .with_subtypes(vec!["Human", "Ally"])
        .with_color(vec![ManaColor::White])
        .id();
    for (i, color) in ally_colors.iter().enumerate() {
        s.add_creature(P0, &format!("Aliado {i}"), 1, 1)
            .with_subtypes(vec!["Ally"])
            .with_color(vec![*color]);
    }
    let bear = s
        .add_creature(P0, "Urso", 2, 2)
        .with_subtypes(vec!["Bear"])
        .with_color(vec![ManaColor::Black])
        .id();
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[
            ManaType::White,
            ManaType::Blue,
            ManaType::Black,
            ManaType::Red,
            ManaType::Green,
        ],
    );
    runner
        .act(GameAction::ActivateAbility {
            source_id: tazri,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa a Tazri");
    runner.resolve_top();
    let st = runner.state();
    (
        st.objects[&tazri].power.unwrap_or(0),
        st.objects[&bear].power.unwrap_or(0),
    )
}

/// CR 105.1 + CR 608.2c: Aliados branco (Tazri), azul e vermelho — três cores,
/// +3/+3 para os Aliados; o Urso preto não é Aliado e não conta nem ganha.
#[test]
fn general_tazri_pumps_allies_by_their_colors() {
    use engine::types::mana::ManaColor;
    assert_eq!(general_tazri(&[ManaColor::Blue, ManaColor::Red]), (6, 2));
}

/// Controle: só a Tazri, uma cor — +1/+1.
#[test]
fn general_tazri_alone_counts_one_color() {
    assert_eq!(general_tazri(&[]), (4, 2));
}

// ---------------------------------------------------------------------------
// Galadriel, Elven-Queen — "... If dominion gets more votes, the Ring tempts
// you, then you put a +1/+1 counter on your Ring-bearer. If guidance gets more
// votes or the vote is tied, draw a card." (CR 701.54a + CR 701.38)
// ---------------------------------------------------------------------------

const GALADRIEL_ELVEN_QUEEN: &str = "Will of the council — At the beginning of combat on your turn, if another Elf entered the battlefield under your control this turn, starting with you, each player votes for dominion or guidance. If dominion gets more votes, the Ring tempts you, then you put a +1/+1 counter on your Ring-bearer. If guidance gets more votes or the vote is tied, draw a card.";

/// P0 tem Galadriel e um 2/2 humano; conjura um Elfo e vai ao combate. Os
/// votos são `votes` (P0, P1); se o Anel tentar P0, o 2/2 vira o Portador.
/// Devolve (marcadores +1/+1 no 2/2, marcadores na Galadriel, cards na mão).
fn galadriel_elven_queen(votes: [&str; 2]) -> (u32, u32, usize) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    let galadriel = s
        .add_creature_from_oracle(P0, "Galadriel", 4, 5, GALADRIEL_ELVEN_QUEEN)
        .with_subtypes(vec!["Elf", "Noble"])
        .id();
    let bearer = s.add_creature(P0, "Portador", 2, 2).id();
    let elf = s
        .add_creature_to_hand(P0, "Elfo", 1, 1)
        .with_subtypes(vec!["Elf"])
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, elf), "conjura o Elfo");
    runner.resolve_top();
    assert_eq!(runner.state().objects[&elf].zone, Zone::Battlefield);
    runner.advance_to_phase(Phase::BeginCombat);
    let mut pending_votes = votes.into_iter();
    let mut voted = 0;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { .. } => {
                let choice = pending_votes.next().expect("um voto por jogador");
                runner
                    .act(GameAction::ChooseOption {
                        choice: choice.to_string(),
                    })
                    .expect("vota");
                voted += 1;
            }
            WaitingFor::ChooseRingBearer { .. } => {
                runner
                    .act(GameAction::ChooseRingBearer { target: bearer })
                    .expect("o 2/2 vira o Portador do Anel");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => break,
        }
    }
    assert_eq!(voted, 2, "os dois jogadores votaram");
    let counters = |id: ObjectId| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (
        counters(bearer),
        counters(galadriel),
        hand_size(&runner, P0),
    )
}

/// CR 701.54a: dominion vence; o Anel tenta P0, o 2/2 vira o Portador e ganha
/// o marcador; P0 não compra.
#[test]
fn galadriel_dominion_puts_a_counter_on_your_ring_bearer() {
    assert_eq!(galadriel_elven_queen(["dominion", "dominion"]), (1, 0, 0));
}

/// Controle: empate; P0 compra um card e ninguém ganha marcador.
#[test]
fn galadriel_tied_vote_draws_a_card_instead() {
    assert_eq!(galadriel_elven_queen(["dominion", "guidance"]), (0, 0, 1));
}

// ---------------------------------------------------------------------------
// Oblivious Bookworm
// ---------------------------------------------------------------------------

const OBLIVIOUS_BOOKWORM: &str = "At the beginning of your end step, you may draw a card. If you do, discard a card unless a permanent entered the battlefield face down under your control this turn or you turned a permanent face up this turn.";

/// O que P0 faz com uma criatura Morph {0} antes do fim do turno.
#[derive(Clone, Copy)]
enum BookwormSetup {
    Nothing,
    CastFaceDown,
    /// Já estava virada para baixo (a entrada é de outro turno) e P0 a vira.
    TurnFaceUpOnly,
}

/// P0 tem Oblivious Bookworm e uma criatura Morph {0}; faz `setup` e vai ao
/// fim do turno, aceita comprar e descarta se pedirem. Devolve quantos cards a
/// mão ganhou na etapa final.
fn oblivious_bookworm(setup: BookwormSetup) -> i32 {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.add_creature_from_oracle(P0, "Oblivious Bookworm", 2, 3, OBLIVIOUS_BOOKWORM);
    s.add_card_to_hand(P0, "Carta");
    let morph = s
        .add_creature_to_hand_from_oracle(P0, "Bruto Oculto", 3, 3, "Morph {0}")
        .id();
    let mut runner = s.build();
    if !matches!(setup, BookwormSetup::Nothing) {
        give_mana(
            &mut runner,
            0,
            &[
                ManaType::Colorless,
                ManaType::Colorless,
                ManaType::Colorless,
            ],
        );
        let card_id = runner.state().objects[&morph].card_id;
        runner
            .act(GameAction::PlayFaceDown {
                object_id: morph,
                card_id,
            })
            .expect("conjura virada para baixo");
        runner.advance_until_stack_empty();
        assert!(runner.state().objects[&morph].face_down);
    }
    if let BookwormSetup::TurnFaceUpOnly = setup {
        // CR 403.3: a entrada virada para baixo fica num turno anterior.
        runner.state_mut().battlefield_entries_this_turn.clear();
        runner
            .act(GameAction::TurnFaceUp {
                object_id: morph,
                x: 0,
            })
            .expect("vira para cima");
        runner.advance_until_stack_empty();
        assert!(!runner.state().objects[&morph].face_down);
    }
    let before = hand_size(&runner, P0) as i32;
    // Passa pelo resto do turno sem atalhos de fase, sem atacar.
    for _ in 0..40 {
        if runner.state().phase == Phase::End {
            break;
        }
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            runner.declare_attackers(&[]).expect("sem atacantes");
        } else {
            runner.act(GameAction::PassPriority).expect("passa");
        }
    }
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("compra");
            }
            WaitingFor::DiscardChoice { cards, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![cards[0]],
                    })
                    .expect("descarta");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    hand_size(&runner, P0) as i32 - before
}

/// Controle: nada virado — compra e descarta, a mão fica igual.
#[test]
fn oblivious_bookworm_discards_without_face_down_activity() {
    assert_eq!(oblivious_bookworm(BookwormSetup::Nothing), 0);
}

/// CR 708.2 + CR 403.3: uma permanente entrou virada para baixo neste turno —
/// compra sem descartar.
#[test]
fn oblivious_bookworm_keeps_the_card_after_a_face_down_entry() {
    assert_eq!(oblivious_bookworm(BookwormSetup::CastFaceDown), 1);
}

/// CR 116.2b + CR 702.37e: P0 virou uma permanente para cima neste turno —
/// compra sem descartar.
#[test]
fn oblivious_bookworm_keeps_the_card_after_turning_a_permanent_face_up() {
    assert_eq!(oblivious_bookworm(BookwormSetup::TurnFaceUpOnly), 1);
}

// ---------------------------------------------------------------------------
// Kaust, Eyes of the Glade
// ---------------------------------------------------------------------------

const KAUST_EYES_OF_THE_GLADE: &str = "Whenever a creature you control that was turned face up this turn deals combat damage to a player, draw a card.\n{T}: Turn target face-down attacking creature you control face up.";

/// P0 tem Kaust e uma criatura Morph {0} virada para baixo que ataca P1; se
/// `turn_up`, a vira para cima depois de declarar o ataque. Devolve quantos
/// cards a mão de P0 ganhou com o dano de combate.
fn kaust_eyes_of_the_glade(turn_up: bool) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.add_creature_from_oracle(P0, "Kaust", 2, 2, KAUST_EYES_OF_THE_GLADE);
    let morph = s
        .add_creature_to_hand_from_oracle(P0, "Bruto Oculto", 3, 3, "Morph {0}")
        .id();
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    let card_id = runner.state().objects[&morph].card_id;
    runner
        .act(GameAction::PlayFaceDown {
            object_id: morph,
            card_id,
        })
        .expect("conjura virada para baixo");
    runner.advance_until_stack_empty();
    // CR 302.6: como se tivesse entrado num turno anterior.
    runner
        .state_mut()
        .objects
        .get_mut(&morph)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(morph, engine::game::combat::AttackTarget::Player(P1))])
        .expect("ataca");
    if turn_up {
        runner
            .act(GameAction::TurnFaceUp {
                object_id: morph,
                x: 0,
            })
            .expect("vira para cima");
        runner.advance_until_stack_empty();
        assert!(!runner.state().objects[&morph].face_down);
    }
    let before = hand_size(&runner, P0);
    runner.combat_damage();
    runner.advance_until_stack_empty();
    hand_size(&runner, P0) - before
}

/// CR 708.8 + CR 510.2: a criatura virada para cima neste turno causa dano de
/// combate a P1; P0 compra um card.
#[test]
fn kaust_draws_when_a_creature_turned_face_up_deals_combat_damage() {
    assert_eq!(kaust_eyes_of_the_glade(true), 1);
}

/// Controle: a mesma criatura atacando virada para baixo não dispara a Kaust.
#[test]
fn kaust_ignores_a_creature_that_stayed_face_down() {
    assert_eq!(kaust_eyes_of_the_glade(false), 0);
}

// ---------------------------------------------------------------------------
// Hateful Eidolon / Stone Haven Outfitter — "Whenever an enchanted creature
// dies, draw a card for each Aura you controlled that was attached to it." /
// "Whenever an equipped creature you control dies, draw a card."
// (CR 603.10a + CR 603.6e)
// ---------------------------------------------------------------------------

const HATEFUL_EIDOLON: &str = "Lifelink\nWhenever an enchanted creature dies, draw a card for each Aura you controlled that was attached to it.";
const STONE_HAVEN_OUTFITTER: &str = "Equipped creatures you control get +1/+1.\nWhenever an equipped creature you control dies, draw a card.";

/// Conjura (de graça) "Destroy target creature." de P0 mirando `victim` e
/// devolve quantos cards P0 comprou na resolução.
fn destroy_and_count_draws(
    mut s: GameScenario,
    victim: impl FnOnce(&mut GameScenario) -> ObjectId,
    setup: impl FnOnce(&mut GameRunner, ObjectId),
) -> usize {
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let victim = victim(&mut s);
    let kill = s
        .add_spell_to_hand(P0, "Destruir", false)
        .with_mana_cost(free())
        .from_oracle_text("Destroy target creature.")
        .id();
    let mut runner = s.build();
    setup(&mut runner, victim);
    flush_layers(&mut runner);
    let before = runner.state().players[0].library.len();
    runner.cast(kill).target_object(victim).resolve();
    resolve_stack(&mut runner);
    assert_eq!(
        runner.state().objects[&victim].zone,
        Zone::Graveyard,
        "a criatura morreu"
    );
    before - runner.state().players[0].library.len()
}

/// P0 tem Hateful Eidolon; um 2/2 de P0 leva `mine` Auras de P0 e `theirs`
/// Auras de P1 e morre. Devolve quantos cards P0 comprou.
fn hateful_eidolon(mine: usize, theirs: usize) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Hateful Eidolon", 3, 2, HATEFUL_EIDOLON);
    let mut auras = Vec::new();
    for i in 0..mine + theirs {
        let owner = if i < mine { P0 } else { P1 };
        auras.push(
            s.add_enchantment_from_oracle(owner, &format!("Aura {i}"), "Enchant creature")
                .with_subtypes(vec!["Aura"])
                .id(),
        );
    }
    destroy_and_count_draws(
        s,
        |s| s.add_creature(P0, "Hospedeiro", 2, 2).id(),
        move |runner, host| {
            for aura in auras {
                engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
            }
        },
    )
}

/// CR 603.10a + CR 603.6e: a criatura morreu com duas Auras de P0 e uma de P1:
/// P0 compra duas.
#[test]
fn hateful_eidolon_draws_for_each_of_your_auras_on_the_dead_creature() {
    assert_eq!(hateful_eidolon(2, 1), 2);
}

/// Controle: sem Aura, a criatura que morre não é encantada e nada dispara.
#[test]
fn hateful_eidolon_ignores_an_unenchanted_creature() {
    assert_eq!(hateful_eidolon(0, 0), 0);
}

/// P0 tem Stone Haven Outfitter; morre um 2/2 de `host_owner` que tem (se
/// `equipped`) um Equipamento do mesmo jogador. Devolve quantos cards P0
/// comprou.
fn stone_haven_outfitter(host_owner: PlayerId, equipped: bool) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Stone Haven Outfitter", 2, 2, STONE_HAVEN_OUTFITTER);
    let gear = equipped.then(|| {
        s.add_artifact_from_oracle(host_owner, "Espada", "Equip {1}")
            .with_subtypes(vec!["Equipment"])
            .id()
    });
    destroy_and_count_draws(
        s,
        |s| s.add_creature(host_owner, "Portador", 2, 2).id(),
        move |runner, host| {
            if let Some(gear) = gear {
                engine::game::effects::attach::attach_to(runner.state_mut(), gear, host);
            }
        },
    )
}

/// CR 603.10a: a criatura equipada de P0 morre e P0 compra um card.
#[test]
fn stone_haven_outfitter_draws_when_your_equipped_creature_dies() {
    assert_eq!(stone_haven_outfitter(P0, true), 1);
}

/// Controle: sem Equipamento, ou sendo a criatura de P1, nada dispara.
#[test]
fn stone_haven_outfitter_ignores_unequipped_and_opponent_creatures() {
    assert_eq!(stone_haven_outfitter(P0, false), 0);
    assert_eq!(stone_haven_outfitter(P1, true), 0);
}

// ---------------------------------------------------------------------------
// Gyome, Master Chef — "At the beginning of your end step, create a number of
// Food tokens equal to the number of nontoken creatures you had enter the
// battlefield under your control this turn." (CR 111.1 + CR 403.3)
// ---------------------------------------------------------------------------

const GYOME_MASTER_CHEF: &str = "Trample\nAt the beginning of your end step, create a number of Food tokens equal to the number of nontoken creatures you had enter the battlefield under your control this turn.\n{1}, Sacrifice a Food: Target creature gains indestructible until end of turn. Tap it.";

/// P0 tem Gyome; conjura `creatures` criaturas (não fichas) e uma mágica que
/// cria `tokens` fichas de criatura 1/1, depois vai à etapa final. Devolve
/// quantas Comidas P0 controla.
fn gyome_master_chef(creatures: usize, tokens: usize) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Gyome, Master Chef", 5, 3, GYOME_MASTER_CHEF);
    let bodies: Vec<_> = (0..creatures)
        .map(|i| {
            s.add_creature_to_hand(P0, &format!("Cozinheiro {i}"), 1, 1)
                .with_mana_cost(free())
                .id()
        })
        .collect();
    let maker = s
        .add_spell_to_hand(P0, "Brigada", false)
        .with_mana_cost(free())
        .from_oracle_text(&format!(
            "Create {tokens} 1/1 white Soldier creature tokens."
        ))
        .id();
    let mut runner = s.build();
    for body in bodies {
        assert!(try_cast(&mut runner, body), "conjura a criatura");
        resolve_stack(&mut runner);
    }
    if tokens > 0 {
        assert!(try_cast(&mut runner, maker), "conjura a Brigada");
        resolve_stack(&mut runner);
    }
    for _ in 0..40 {
        if runner.state().phase == Phase::End {
            break;
        }
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            runner.declare_attackers(&[]).expect("sem atacantes");
        } else {
            runner.act(GameAction::PassPriority).expect("passa");
        }
    }
    resolve_stack(&mut runner);
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let o = &runner.state().objects[id];
            o.controller == P0 && o.card_types.subtypes.iter().any(|t| t == "Food")
        })
        .count()
}

/// CR 111.1 + CR 403.3: duas criaturas conjuradas e duas fichas entraram;
/// só as duas que não são fichas contam.
#[test]
fn gyome_counts_only_nontoken_creatures_that_entered() {
    assert_eq!(gyome_master_chef(2, 2), 2);
}

/// Controle: só fichas entraram — nenhuma Comida.
#[test]
fn gyome_makes_no_food_for_tokens_alone() {
    assert_eq!(gyome_master_chef(0, 2), 0);
}

// ---------------------------------------------------------------------------
// Polluted Cistern (porta da Sala Polluted Cistern // Dim Oubliette)
// ---------------------------------------------------------------------------

const POLLUTED_CISTERN: &str = "Whenever one or more cards are put into your graveyard from your library, each opponent loses 1 life for each card type among those cards.";

/// P0 controla a porta Polluted Cistern; o topo do grimório de P0 recebe as
/// cartas descritas por `milled` (de cima para baixo: 'c' criatura, 'l'
/// terreno, 's' feitiço) e P0 conjura "Mill N cards." com N = cartas. Devolve
/// a vida de P1 depois de tudo resolver.
fn polluted_cistern_opponent_life(milled: &str) -> i32 {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Polluted Cistern", POLLUTED_CISTERN);
    // Fundo do grimório: cartas que não serão moídas.
    for i in 0..3 {
        s.add_land_to_library_top(P0, &format!("Fundo {i}"));
    }
    // `add_*_to_library_top` empilha: insere do fundo para o topo.
    for (i, kind) in milled.chars().rev().enumerate() {
        match kind {
            'c' => {
                s.add_creature_to_library_top(P0, &format!("Criatura {i}"), 2, 2);
            }
            'l' => {
                s.add_land_to_library_top(P0, &format!("Terreno {i}"));
            }
            's' => {
                s.add_spell_to_library_top(P0, &format!("Feitiço {i}"), false);
            }
            other => panic!("tipo desconhecido {other}"),
        }
    }
    let mill = s
        .add_spell_to_hand(P0, "Moagem", false)
        .with_mana_cost(free())
        .from_oracle_text(&format!("Mill {} cards.", milled.len()))
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, mill), "conjura a moagem");
    resolve_stack(&mut runner);
    let milled_in_graveyard = runner
        .state()
        .players
        .iter()
        .find(|p| p.id == P0)
        .map(|p| p.graveyard.len())
        .unwrap();
    // As N cartas moídas + o próprio feitiço de moagem.
    assert_eq!(milled_in_graveyard, milled.len() + 1, "N cartas moídas");
    runner
        .state()
        .players
        .iter()
        .find(|p| p.id == P1)
        .unwrap()
        .life
}

/// CR 205.2a + CR 603.2c + CR 608.2c: uma criatura, um terreno e um feitiço
/// moídos juntos são três tipos de carta — o oponente perde 3.
#[test]
fn polluted_cistern_drains_one_per_card_type_among_milled_cards() {
    assert_eq!(polluted_cistern_opponent_life("cls"), 17);
}

/// Controle: três terrenos moídos são um só tipo de carta — perde 1.
#[test]
fn polluted_cistern_counts_a_repeated_card_type_once() {
    assert_eq!(polluted_cistern_opponent_life("lll"), 19);
}

// ---------------------------------------------------------------------------
// Candlekeep Inspiration
// ---------------------------------------------------------------------------

const CANDLEKEEP_INSPIRATION: &str = "Until end of turn, creatures you control have base power and toughness X/X, where X is the number of cards you own in exile and in your graveyard that are instant cards, are sorcery cards, and/or have an Adventure.";

/// P0 controla uma criatura 5/5; o cemitério de P0 tem `gy_spells` mágicas
/// instantâneas/feitiços e uma criatura; o exílio tem `exile_spells`
/// mágicas de P0 e uma instantânea de P1. P0 conjura Candlekeep Inspiration.
/// Devolve o P/T da criatura.
fn candlekeep_inspiration(gy_spells: usize, exile_spells: usize) -> (i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let body = s.add_creature(P0, "Aprendiz", 5, 5).id();
    for i in 0..gy_spells {
        s.add_spell_to_graveyard(P0, &format!("Pergaminho {i}"), i % 2 == 0);
    }
    s.add_creature_to_graveyard(P0, "Criatura morta", 2, 2);
    for i in 0..exile_spells {
        s.add_spell_to_exile(P0, &format!("Exilada {i}"), i % 2 == 1);
    }
    s.add_spell_to_exile(P1, "Instantânea alheia", true);
    let spell = s
        .add_spell_to_hand(P0, "Candlekeep Inspiration", false)
        .with_mana_cost(free())
        .from_oracle_text(CANDLEKEEP_INSPIRATION)
        .id();
    let mut runner = s.build();
    assert!(
        try_cast(&mut runner, spell),
        "conjura Candlekeep Inspiration"
    );
    resolve_stack(&mut runner);
    let o = &runner.state().objects[&body];
    (o.power.unwrap_or(0), o.toughness.unwrap_or(0))
}

/// CR 613.4b + CR 608.2h + CR 404.2: duas mágicas no cemitério e uma no exílio
/// de P0 — X é fixado ao aplicar o efeito, com o próprio Candlekeep ainda na
/// pilha, então a criatura vira 3/3.
#[test]
fn candlekeep_inspiration_counts_owned_instants_and_sorceries_in_exile_and_graveyard() {
    assert_eq!(candlekeep_inspiration(2, 1), (3, 3));
}

/// Controle: um feitiço no cemitério; a carta de criatura e a instantânea
/// exilada de P1 não contam — 1/1.
#[test]
fn candlekeep_inspiration_ignores_creature_cards_and_foreign_exile() {
    assert_eq!(candlekeep_inspiration(1, 0), (1, 1));
}

// ---------------------------------------------------------------------------
// Happily Ever After
// ---------------------------------------------------------------------------

const HAPPILY_EVER_AFTER: &str = "When this enchantment enters, each player gains 5 life and draws a card.\nAt the beginning of your upkeep, if there are five colors among permanents you control, there are six or more card types among permanents you control and/or cards in your graveyard, and your life total is greater than or equal to your starting life total, you win the game.";

/// Passa prioridade (e responde o que for pedido) até a manutenção do
/// jogador `upkeep_of` esvaziar a pilha, ou até o jogo acabar.
fn pass_until_upkeep_settles(runner: &mut GameRunner, upkeep_of: PlayerId) {
    let mut reached = false;
    for _ in 0..200 {
        let st = runner.state();
        if matches!(st.waiting_for, WaitingFor::GameOver { .. }) {
            return;
        }
        let in_upkeep = st.phase == Phase::Upkeep && st.active_player == upkeep_of;
        reached |= in_upkeep;
        if reached && !in_upkeep {
            return;
        }
        match st.waiting_for.clone() {
            WaitingFor::Priority { .. } if in_upkeep && st.stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("sem atacantes");
            }
            _ => {
                let pick = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(pick).expect("responde");
            }
        }
    }
    panic!("a manutenção de {upkeep_of:?} não chegou");
}

/// P0 controla Happily Ever After (branco) e criaturas azul, preta, vermelha
/// e verde (uma delas artefato) e uma Floresta; no cemitério há uma
/// instantânea e, se `with_sorcery`, um feitiço. Vai até a manutenção de P0 e
/// devolve o vencedor, se houver.
fn happily_ever_after(with_sorcery: bool) -> Option<PlayerId> {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    s.add_enchantment_from_oracle(P0, "Happily Ever After", HAPPILY_EVER_AFTER)
        .with_color(vec![ManaColor::White]);
    for (i, color) in [
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
    .into_iter()
    .enumerate()
    {
        let mut body = s.add_creature(P0, &format!("Criatura {i}"), 1, 1);
        body.with_color(vec![color]);
        if i == 0 {
            body.as_artifact_creature();
        }
    }
    s.add_basic_land(P0, ManaColor::Green);
    s.add_spell_to_graveyard(P0, "Instantânea", true);
    if with_sorcery {
        s.add_spell_to_graveyard(P0, "Feitiço", false);
    }
    let mut runner = s.build();
    pass_until_upkeep_settles(&mut runner, P1);
    pass_until_upkeep_settles(&mut runner, P0);
    match runner.state().waiting_for {
        WaitingFor::GameOver { winner } => winner,
        _ => None,
    }
}

/// CR 104.2b + CR 608.2c: cinco cores, seis tipos de card (encantamento,
/// criatura, artefato e terreno no campo; instantânea e feitiço no cemitério)
/// e vida igual à inicial — P0 vence na própria manutenção.
#[test]
fn happily_ever_after_wins_when_all_three_conditions_hold() {
    assert_eq!(happily_ever_after(true), Some(P0));
}

/// Controle: sem o feitiço são só cinco tipos de card — ninguém vence.
#[test]
fn happily_ever_after_needs_six_card_types() {
    assert_eq!(happily_ever_after(false), None);
}

// ---------------------------------------------------------------------------
// Shaman's Trance — "Other players can't play lands or cast spells from their
// graveyards this turn. You may play lands and cast spells from other players'
// graveyards this turn as though those cards were in your graveyard."
// ---------------------------------------------------------------------------

const SHAMANS_TRANCE: &str = "Other players can't play lands or cast spells from their graveyards this turn. You may play lands and cast spells from other players' graveyards this turn as though those cards were in your graveyard.";

/// P0 na fase principal com Shaman's Trance (grátis) na mão, se `with_trance`.
/// Cemitério de P1: um terreno e um feitiço; cemitério de P0: um terreno.
/// Devolve (runner, terreno de P1, feitiço de P1, terreno de P0).
fn shamans_trance(with_trance: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let foreign_land = s.add_land_to_graveyard(P1, "Ilha de P1").id();
    let foreign_spell = s
        .add_spell_to_graveyard(P1, "Feitiço de P1", false)
        .with_mana_cost(free())
        .id();
    let own_land = s.add_land_to_graveyard(P0, "Ilha de P0").id();
    let trance = with_trance.then(|| {
        s.add_spell_to_hand_from_oracle(P0, "Shaman's Trance", true, SHAMANS_TRANCE)
            .with_mana_cost(free())
            .id()
    });
    let mut runner = s.build();
    if let Some(trance) = trance {
        assert!(try_cast(&mut runner, trance), "conjura Shaman's Trance");
        resolve_stack(&mut runner);
    }
    (runner, foreign_land, foreign_spell, own_land)
}

fn try_play_land(runner: &mut GameRunner, land: ObjectId) -> bool {
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .is_ok()
}

/// CR 601.3 + CR 404.1: depois do Trance, P0 joga o terreno e conjura o feitiço
/// que estão no cemitério de P1.
#[test]
fn shamans_trance_plays_a_land_and_casts_a_spell_from_another_graveyard() {
    let (mut runner, foreign_land, foreign_spell, _) = shamans_trance(true);
    assert!(
        try_play_land(&mut runner, foreign_land),
        "joga o terreno do cemitério de P1"
    );
    let land = &runner.state().objects[&foreign_land];
    assert_eq!(land.zone, Zone::Battlefield);
    assert_eq!(land.controller, P0);
    assert!(
        try_cast(&mut runner, foreign_spell),
        "conjura o feitiço de P1"
    );
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&foreign_spell].zone, Zone::Graveyard);
    assert!(runner.state().players[1].graveyard.contains(&foreign_spell));
}

/// Controle: o Trance não abre o próprio cemitério de P0 ("other players'"), e
/// sem o Trance o cemitério de P1 continua fechado.
#[test]
fn shamans_trance_does_not_open_the_casters_own_graveyard() {
    let (mut runner, _, _, own_land) = shamans_trance(true);
    assert!(!try_play_land(&mut runner, own_land));
    assert_eq!(runner.state().objects[&own_land].zone, Zone::Graveyard);

    let (mut runner, foreign_land, foreign_spell, _) = shamans_trance(false);
    assert!(!try_play_land(&mut runner, foreign_land));
    assert!(!try_cast(&mut runner, foreign_spell));
}

// ---------------------------------------------------------------------------
// Circle of the Moon Druid — "Bear Form — During your turn, this creature is a
// Bear with base power and toughness 4/2. (It loses all other creature types.)"
// ---------------------------------------------------------------------------

const CIRCLE_OF_THE_MOON_DRUID: &str = "Bear Form — During your turn, this creature is a Bear with base power and toughness 4/2. (It loses all other creature types.)";

/// O Druida (2/4 Human Elf Druid) controlado por `controller`, no turno de P0.
/// Devolve (poder, resistência, subtipos).
fn circle_of_the_moon_druid(controller: PlayerId) -> (i32, i32, Vec<String>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let druid = s
        .add_creature(controller, "Circle of the Moon Druid", 2, 4)
        .with_subtypes(vec!["Human", "Elf", "Druid"])
        .from_oracle_text(CIRCLE_OF_THE_MOON_DRUID)
        .id();
    let mut runner = s.build();
    // O catálogo de tipos de criatura vem do banco de cartas em jogo real.
    runner.state_mut().all_creature_types =
        ["Human", "Elf", "Druid", "Bear"].map(String::from).to_vec();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let o = &runner.state().objects[&druid];
    (
        o.power.unwrap_or(0),
        o.toughness.unwrap_or(0),
        o.card_types.subtypes.clone(),
    )
}

/// CR 205.1a + CR 613.4b: no turno do controlador o Druida é um Urso 4/2, sem
/// os outros tipos de criatura.
#[test]
fn circle_of_the_moon_druid_is_a_4_2_bear_during_its_controllers_turn() {
    assert_eq!(
        circle_of_the_moon_druid(P0),
        (4, 2, vec!["Bear".to_string()])
    );
}

/// Controle: no turno do oponente o Druida segue 2/4 Human Elf Druid.
#[test]
fn circle_of_the_moon_druid_keeps_its_own_form_on_an_opponents_turn() {
    let (power, toughness, subtypes) = circle_of_the_moon_druid(P1);
    assert_eq!((power, toughness), (2, 4));
    assert_eq!(subtypes, vec!["Human", "Elf", "Druid"]);
}

// ---------------------------------------------------------------------------
// Quakebringer — "At the beginning of your upkeep, Quakebringer deals 2 damage
// to each opponent. This ability triggers only if Quakebringer is on the
// battlefield or if Quakebringer is in your graveyard and you control a Giant."
// ---------------------------------------------------------------------------

const QUAKEBRINGER: &str = "Your opponents can't gain life.\nAt the beginning of your upkeep, Quakebringer deals 2 damage to each opponent. This ability triggers only if Quakebringer is on the battlefield or if Quakebringer is in your graveyard and you control a Giant.\nForetell {2}{R}{R}";

/// Passa a prioridade (sem atacar nem bloquear) até a próxima manutenção de P0,
/// parando com a prioridade na manutenção, antes de resolver os gatilhos dela.
fn to_next_own_upkeep(runner: &mut GameRunner) {
    let start = runner.state().turn_number;
    for _ in 0..400 {
        let st = runner.state();
        if st.turn_number > start
            && st.active_player == P0
            && st.phase == Phase::Upkeep
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("sem ação em {other:?}")),
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("não chegou à manutenção de P0");
}

/// Leva o jogo até a próxima manutenção de P0 e devolve (se o gatilho foi para
/// a pilha, vida de P1 depois de resolvê-lo). Com `giant_leaves`, o Gigante sai
/// do campo com o gatilho já na pilha.
fn quakebringer(on_battlefield: bool, with_giant: bool, giant_leaves: bool) -> (bool, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    if on_battlefield {
        s.add_creature(P0, "Quakebringer", 5, 4)
            .with_subtypes(vec!["Giant", "Berserker"])
            .from_oracle_text(QUAKEBRINGER);
    } else {
        s.add_creature_to_graveyard(P0, "Quakebringer", 5, 4)
            .with_subtypes(vec!["Giant", "Berserker"])
            .from_oracle_text(QUAKEBRINGER);
    }
    let giant = with_giant.then(|| {
        s.add_creature(P0, "Gigante", 3, 3)
            .with_subtypes(vec!["Giant"])
            .id()
    });
    for i in 0..4 {
        s.add_card_to_library_top(P0, &format!("Fundo P0 {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    to_next_own_upkeep(&mut runner);
    let triggered = !runner.state().stack.is_empty();
    if giant_leaves {
        let giant = giant.expect("há um Gigante");
        engine::game::zones::move_to_zone(
            runner.state_mut(),
            giant,
            Zone::Graveyard,
            &mut Vec::new(),
        );
    }
    resolve_stack(&mut runner);
    (triggered, life(&runner, P1))
}

/// CR 113.6b: no cemitério, com um Gigante em campo, o gatilho dispara e causa
/// 2 de dano ao oponente.
#[test]
fn quakebringer_triggers_from_the_graveyard_with_a_giant() {
    assert_eq!(quakebringer(false, true, false), (true, 18));
}

/// Controle: no cemitério sem Gigante a habilidade não dispara.
#[test]
fn quakebringer_in_the_graveyard_without_a_giant_does_not_trigger() {
    assert_eq!(quakebringer(false, false, false), (false, 20));
}

/// CR 113.6b: no campo de batalha dispara mesmo sem outro Gigante.
#[test]
fn quakebringer_triggers_on_the_battlefield() {
    assert_eq!(quakebringer(true, false, false), (true, 18));
}

/// CR 603.4: a frase "triggers only if" não é um "if" interveniente; o Gigante
/// sair com o gatilho na pilha não impede o dano.
#[test]
fn quakebringer_resolves_after_the_giant_leaves() {
    assert_eq!(quakebringer(false, true, true), (true, 18));
}

// ---------------------------------------------------------------------------
// Out of Time — "When this enchantment enters, untap all creatures, then those
// creatures phase out until this enchantment leaves the battlefield. Put a time
// counter on this enchantment for each creature that phased out this way.
// Vanishing"
// ---------------------------------------------------------------------------

const OUT_OF_TIME: &str = "When this enchantment enters, untap all creatures, then those creatures phase out until this enchantment leaves the battlefield. Put a time counter on this enchantment for each creature that phased out this way.\nVanishing (At the beginning of your upkeep, remove a time counter from this enchantment. When the last is removed, sacrifice it.)";

/// Conjura Out of Time com `creatures` criaturas em campo e devolve (marcadores
/// depois da entrada, marcadores depois da próxima manutenção de P0, zona do
/// encantamento depois dela).
fn out_of_time(creatures: usize) -> (u32, u32, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let enchantment = s
        .add_enchantment_to_hand_from_oracle(P0, "Out of Time", OUT_OF_TIME)
        // A lista de palavras-chave do MTGJSON traz "Vanishing" sem número.
        .from_oracle_text_with_keywords(&["Vanishing"], OUT_OF_TIME)
        .id();
    for i in 0..creatures {
        let owner = if i % 2 == 0 { P0 } else { P1 };
        s.add_creature(owner, &format!("Criatura {i}"), 2, 2);
    }
    for i in 0..4 {
        s.add_card_to_library_top(P0, &format!("Fundo P0 {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&enchantment)
        .unwrap()
        .mana_cost = free();
    assert!(try_cast(&mut runner, enchantment), "conjura Out of Time");
    resolve_stack(&mut runner);
    let after_entry = time_counters(&runner, enchantment);
    to_next_own_upkeep(&mut runner);
    resolve_stack(&mut runner);
    let after_upkeep = time_counters(&runner, enchantment);
    (
        after_entry,
        after_upkeep,
        runner.state().objects[&enchantment].zone,
    )
}

/// CR 702.63b: Vanishing sem número tira um marcador de tempo na manutenção; os
/// marcadores vêm da habilidade de entrada (um por criatura que sumiu).
#[test]
fn out_of_time_vanishing_removes_a_counter_each_upkeep() {
    assert_eq!(out_of_time(3), (3, 2, Zone::Battlefield));
}

/// CR 702.63b: com um marcador só, a manutenção tira o último e o encantamento
/// é sacrificado.
#[test]
fn out_of_time_is_sacrificed_when_the_last_counter_goes() {
    let (entry, upkeep, zone) = out_of_time(1);
    assert_eq!((entry, upkeep, zone), (1, 0, Zone::Graveyard));
}

/// Controle (CR 702.63b): sem criaturas não entra marcador nenhum (o Vanishing
/// sem número não põe marcadores) e o encantamento continua em campo.
#[test]
fn out_of_time_without_creatures_gets_no_time_counters() {
    assert_eq!(out_of_time(0), (0, 0, Zone::Battlefield));
}

// ---------------------------------------------------------------------------
// Barrowgoyf — "Whenever this creature deals combat damage to a player, you may
// mill that many cards. If you do, you may put a creature card from among them
// into your hand."
// ---------------------------------------------------------------------------

const BARROWGOYF_TRIGGER: &str = "Whenever this creature deals combat damage to a player, you may mill that many cards. If you do, you may put a creature card from among them into your hand.";

/// Um 2/3 com o gatilho do Barrowgoyf ataca sem bloqueio. O topo do grimório
/// tem uma criatura e um terreno. Com `mill`, aceita moer e escolhe a criatura;
/// sem, recusa. Devolve (zona da criatura do topo, zona do terreno).
fn barrowgoyf(mill: bool) -> (Zone, Zone) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    let land = s.add_land_to_library_top(P0, "Terreno do topo").id();
    let creature = s
        .add_creature_to_library_top(P0, "Criatura do topo", 3, 3)
        .id();
    let goyf = s
        .add_creature_from_oracle(P0, "Barrowgoyf", 2, 3, BARROWGOYF_TRIGGER)
        .id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(goyf, AttackTarget::Player(P1))])
        .expect("ataca");
    // Sem bloqueadores possíveis, o jogo segue até o dano de combate e o
    // gatilho pergunta se mói.
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => break,
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueio");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada no combate: {other:?}"),
        }
    }
    if mill {
        drive_preferring(&mut runner, creature);
    } else {
        for _ in 0..40 {
            match runner.state().waiting_for.clone() {
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => {
                    runner.act(GameAction::PassPriority).expect("passa");
                }
                WaitingFor::OptionalEffectChoice { .. } => {
                    runner
                        .act(GameAction::DecideOptionalEffect { accept: false })
                        .expect("recusa moer");
                }
                other => panic!("pergunta inesperada ao recusar: {other:?}"),
            }
        }
    }
    let st = runner.state();
    (st.objects[&creature].zone, st.objects[&land].zone)
}

/// CR 701.17a + CR 608.2c: mói as 2 cartas do dano e a criatura moída vai para
/// a mão; o terreno fica no cemitério.
#[test]
fn barrowgoyf_mills_and_returns_a_milled_creature() {
    assert_eq!(barrowgoyf(true), (Zone::Hand, Zone::Graveyard));
}

/// Controle (CR 608.2c): sem moer, nada sai do grimório e nada vai para a mão.
#[test]
fn barrowgoyf_declining_the_mill_puts_nothing_into_hand() {
    assert_eq!(barrowgoyf(false), (Zone::Library, Zone::Library));
}

// ---------------------------------------------------------------------------
// Yes Man, Personal Securitron — "{T}: Target opponent gains control of Yes
// Man. When they do, you draw two cards and put a quest counter on Yes Man.
// Activate only during your turn."
// ---------------------------------------------------------------------------

const YES_MAN: &str = "{T}: Target opponent gains control of Yes Man. When they do, you draw two cards and put a quest counter on Yes Man. Activate only during your turn.\nWild Card — When Yes Man leaves the battlefield, its owner creates a tapped 1/1 white Soldier creature token for each quest counter on it.";

/// Ativa a habilidade de {T} do Yes Man de P0 mirando P1. Devolve (controlador
/// do Yes Man, cartas compradas por P0, marcadores de missão nele).
fn yes_man() -> (PlayerId, usize, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let yes_man = s
        .add_creature_from_oracle(P0, "Yes Man", 2, 2, YES_MAN)
        .id();
    s.with_library_top(P0, &["C1", "C2", "C3", "C4"]);
    let mut runner = s.build();
    let before = hand_size(&runner, P0);
    runner
        .act(GameAction::ActivateAbility {
            source_id: yes_man,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa");
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Player(P1)),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let quest = st.objects[&yes_man]
        .counters
        .iter()
        .filter(|(kind, _)| {
            matches!(kind, engine::types::counter::CounterType::Generic(name) if name == "quest")
        })
        .map(|(_, n)| *n)
        .sum();
    (
        st.objects[&yes_man].controller,
        hand_size(&runner, P0) - before,
        quest,
    )
}

/// CR 603.12: "When they do" é o gatilho reflexivo da troca de controle: P1
/// passa a controlar o Yes Man, P0 compra duas cartas e põe um marcador de
/// missão nele.
#[test]
fn yes_man_changes_control_then_draws_two_and_adds_a_quest_counter() {
    assert_eq!(yes_man(), (P1, 2, 1));
}

/// Controle: no turno do oponente a habilidade não pode ser ativada.
#[test]
fn yes_man_cannot_be_activated_on_an_opponents_turn() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let yes_man = s
        .add_creature_from_oracle(P0, "Yes Man", 2, 2, YES_MAN)
        .id();
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P0;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P0 };
    assert!(runner
        .act(GameAction::ActivateAbility {
            source_id: yes_man,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_err());
}

// ---------------------------------------------------------------------------
// Summon: Kujata — capítulo III: descarta, compra duas e, se descartou, causa
// dano igual ao valor de mana da carta descartada a cada oponente.
// ---------------------------------------------------------------------------

const SUMMON_KUJATA: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Lightning — This creature deals 3 damage to each of up to two target creatures.\nII — Ice — Up to three target creatures can't block this turn.\nIII — Fire — Discard a card, then draw two cards. When you discard a card this way, this creature deals damage equal to that card's mana value to each opponent.\nTrample, haste";

/// Coloca a saga com dois marcadores de saber, leva P0 da manutenção à fase
/// principal (o capítulo III dispara) e descarta `discard_ogre` → o Ogro de
/// valor de mana 4, senão a carta comprada na etapa de compra (valor 0).
/// Devolve (vida de P1, tamanho da mão de P0, Ogro no cemitério).
fn summon_kujata(discard_ogre: bool) -> (i32, usize, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let saga = s
        .add_creature(P0, "Summon: Kujata", 7, 5)
        .as_enchantment()
        .with_subtypes(vec!["Saga", "Ox"])
        .from_oracle_text_with_keywords(&["Trample", "Haste"], SUMMON_KUJATA)
        .id();
    let ogre = s
        .add_creature_to_hand(P0, "Ogro", 4, 4)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 4,
        })
        .id();
    for i in 0..4 {
        s.add_card_to_library_top(P0, &format!("Fundo P0 {i}"));
    }
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        state
            .objects
            .get_mut(&saga)
            .unwrap()
            .counters
            .insert(engine::types::counter::CounterType::Lore, 2);
        state.turn_number = 2;
        state.active_player = P0;
        state.phase = Phase::Upkeep;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    runner.advance_to_phase_collecting_events(Phase::PreCombatMain);
    let drawn = *runner.state().players[0]
        .hand
        .iter()
        .find(|&&id| id != ogre)
        .expect("a carta da etapa de compra");
    drive_preferring(&mut runner, if discard_ogre { ogre } else { drawn });
    let in_graveyard = runner.state().players[0].graveyard.contains(&ogre);
    (life(&runner, P1), hand_size(&runner, P0), in_graveyard)
}

/// CR 608.2c + CR 603.12: a compra entre o descarte e o "this way" não apaga o
/// descarte; o Ogro (valor de mana 4) causa 4 de dano a P1.
#[test]
fn summon_kujata_chapter_three_deals_the_discarded_cards_mana_value() {
    assert_eq!(summon_kujata(true), (16, 3, true));
}

/// Controle: descartar uma carta de valor de mana 0 não causa dano, e o Ogro
/// fica na mão.
#[test]
fn summon_kujata_discarding_a_zero_mana_value_card_deals_no_damage() {
    assert_eq!(summon_kujata(false), (20, 3, false));
}

// ---------------------------------------------------------------------------
// Azula, Ruthless Firebender — "an experience counter for each player who
// discarded a card this turn".
// ---------------------------------------------------------------------------

const AZULA: &str = "Firebending 1 (Whenever this creature attacks, add {R}. This mana lasts until end of combat.)\nWhenever Azula attacks, you may discard a card. Then you get an experience counter for each player who discarded a card this turn.\n{2}{B}: Until end of turn, Azula gets +1/+1 for each experience counter you have and gains menace.";

/// Azula ataca; `discard` aceita o descarte opcional e `opponent_discarded`
/// marca que P1 já descartou uma carta neste turno. Devolve os marcadores de
/// experiência de P0.
fn azula(discard: bool, opponent_discarded: bool) -> u32 {
    use engine::game::combat::AttackTarget;
    use engine::types::player::PlayerCounterKind;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let azula = s
        .add_creature_from_oracle(P0, "Azula, Ruthless Firebender", 3, 3, AZULA)
        .id();
    s.add_card_to_hand(P0, "Carta na mão");
    let mut runner = s.build();
    if opponent_discarded {
        runner
            .state_mut()
            .cards_discarded_this_turn_by_player
            .insert(P1, 1);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(azula, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: discard })
                    .expect("decide o descarte");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    runner.state().players[0].player_counter(&PlayerCounterKind::Experience)
}

/// CR 701.9a + CR 102.1: P0 descarta e P1 já tinha descartado → dois jogadores
/// descartaram, dois marcadores de experiência.
#[test]
fn azula_counts_every_player_who_discarded_this_turn() {
    assert_eq!(azula(true, true), 2);
}

/// Só P0 descarta → um marcador.
#[test]
fn azula_counts_its_controllers_own_discard() {
    assert_eq!(azula(true, false), 1);
}

/// Controle: ninguém descartou → nenhum marcador.
#[test]
fn azula_without_any_discard_gives_no_experience() {
    assert_eq!(azula(false, false), 0);
}

// ---------------------------------------------------------------------------
// Radiant Strike: "target artifact or tapped creature" admits both classes.
// ---------------------------------------------------------------------------

const RADIANT_STRIKE: &str = "Destroy target artifact or tapped creature. You gain 3 life.";

/// Casts Radiant Strike with one opposing creature, tapped or not. Returns whether the cast
/// was accepted, the creature's zone and the caster's life once the stack is empty.
fn radiant_strike(creature_tapped: bool) -> (bool, Zone, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P1, "Bear", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Radiant Strike", true, RADIANT_STRIKE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    runner.state_mut().objects.get_mut(&bear).unwrap().tapped = creature_tapped;
    let cast = try_cast(&mut runner, spell);
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    (cast, runner.state().objects[&bear].zone, life(&runner, P0))
}

/// CR 115.1a + CR 110.5: "artifact or tapped creature" is two object classes; a tapped
/// creature is a legal target, gets destroyed, and the caster gains 3 life.
#[test]
fn radiant_strike_destroys_a_tapped_creature_and_gains_three() {
    assert_eq!(radiant_strike(true), (true, Zone::Graveyard, 23));
}

/// Controle: with only an untapped creature there is no legal target, so the spell can't be
/// cast, the creature stays and no life is gained.
#[test]
fn radiant_strike_cannot_target_an_untapped_creature() {
    assert_eq!(radiant_strike(false), (false, Zone::Battlefield, 20));
}

// ---------------------------------------------------------------------------
// Narset of the Ancient Way / Cragganwick Cremator — "this way" damage whose
// amount reads "that card's <stat>" keeps the clause's own declared recipient.
// ---------------------------------------------------------------------------

const NARSET_ANCIENT_WAY: &str = "+1: You gain 2 life. Add {U}, {R}, or {W}. Spend this mana only to cast a noncreature spell.\n\u{2212}2: Draw a card, then you may discard a card. When you discard a nonland card this way, Narset deals damage equal to that card's mana value to target creature or planeswalker.\n\u{2212}6: You get an emblem with \"Whenever you cast a noncreature spell, this emblem deals 2 damage to any target.\"";

/// Answers every prompt: a target prompt picks `target`, anything else prefers an
/// action naming `wanted` (the card to discard), then accepting an optional effect.
fn drive_with_target(
    runner: &mut GameRunner,
    wanted: ObjectId,
    target: engine::types::ability::TargetRef,
) {
    let needle = format!("{wanted:?}");
    for _ in 0..80 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(target.clone()),
                }
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&needle))
                    .or_else(|| {
                        actions.iter().find(|a| {
                            matches!(a, GameAction::DecideOptionalEffect { accept: true })
                        })
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
}

/// Activates Narset's −2 with a 4-mana-value creature card (`discard_nonland`) or a
/// land in hand, discards it, and aims the reflexive at P1's 5/5. Returns (damage on
/// the 5/5, the discarded card in the graveyard).
fn narset_minus_two(discard_nonland: bool) -> (u32, bool) {
    use engine::types::ability::{AbilityCost, TargetRef};
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let narset = s
        .add_planeswalker_from_oracle(
            P0,
            "Narset of the Ancient Way",
            "Narset",
            6,
            NARSET_ANCIENT_WAY,
        )
        .as_planeswalker_with_loyalty("Narset", 6)
        .id();
    let discard = if discard_nonland {
        s.add_creature_to_hand(P0, "Ogro", 4, 4)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: 4,
            })
            .id()
    } else {
        s.add_land_to_hand(P0, "Forest").id()
    };
    s.with_library_top(P0, &["Comprada"]);
    let bear = s.add_creature(P1, "Big Bear", 5, 5).id();
    let mut runner = s.build();
    let index = runner.state().objects[&narset]
        .abilities
        .iter()
        .position(|a| matches!(a.cost, Some(AbilityCost::Loyalty { amount: -2 })))
        .expect("−2");
    runner
        .act(GameAction::ActivateAbility {
            source_id: narset,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa o −2");
    drive_with_target(&mut runner, discard, TargetRef::Object(bear));
    let st = runner.state();
    (
        st.objects[&bear].damage_marked,
        st.players[0].graveyard.contains(&discard),
    )
}

/// CR 603.12 + CR 608.2c: discarding a nonland card makes the reflexive trigger,
/// which takes its own target (the 5/5) and deals damage equal to the discarded
/// card's mana value (4).
#[test]
fn narset_minus_two_discarding_a_nonland_card_damages_the_chosen_target() {
    assert_eq!(narset_minus_two(true), (4, true));
}

/// Controle: discarding a land doesn't trigger the reflexive, so no damage.
#[test]
fn narset_minus_two_discarding_a_land_deals_no_damage() {
    assert_eq!(narset_minus_two(false), (0, true));
}

const CRAGGANWICK: &str = "When this creature enters, discard a card at random. If you discard a creature card this way, this creature deals damage equal to that card's power to target player or planeswalker.";

/// Casts Cragganwick Cremator with only a 4-power creature card (`creature_in_hand`) or
/// a land left in hand; its ETB targets P1. Returns P1's life once the stack is empty.
fn cragganwick(creature_in_hand: bool) -> i32 {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let cremator = s
        .add_creature_to_hand_from_oracle(P0, "Cragganwick Cremator", 5, 4, CRAGGANWICK)
        .with_mana_cost(ManaCost::zero())
        .id();
    let in_hand = if creature_in_hand {
        s.add_creature_to_hand(P0, "Ogro", 4, 4).id()
    } else {
        s.add_land_to_hand(P0, "Forest").id()
    };
    let mut runner = s.build();
    assert!(try_cast(&mut runner, cremator), "conjura o Cremator");
    drive_with_target(&mut runner, in_hand, TargetRef::Player(P1));
    life(&runner, P1)
}

/// CR 601.2c + CR 603.3d: the ETB's "target player or planeswalker" is chosen as it
/// goes on the stack; the random discard is the 4-power creature, so P1 takes 4.
#[test]
fn cragganwick_cremator_damages_the_chosen_player_by_the_discarded_power() {
    assert_eq!(cragganwick(true), 16);
}

/// Controle: discarding a land (not a creature card) deals no damage.
#[test]
fn cragganwick_cremator_discarding_a_land_deals_no_damage() {
    assert_eq!(cragganwick(false), 20);
}

const NISSA_STEWARD: &str = "[+2]: Scry 2.\n[0]: Look at the top card of your library. If it's a land card or a creature card with mana value less than or equal to the number of loyalty counters on Nissa, you may put that card onto the battlefield.\n[−6]: Untap up to two target lands you control. They become 5/5 Elemental creatures with flying and haste until end of turn. They're still lands.";

/// What the top card of P0's library is when Nissa's [0] resolves.
enum NissaTop {
    Land,
    Creature { mana_value: u32 },
}

/// Activates the [0] of Nissa, Steward of Elements (4 loyalty) with `top` on P0's
/// library and accepts the "you may". Returns (the top card's zone, Nissa's loyalty).
fn nissa_zero(top: NissaTop) -> (Zone, Option<u32>) {
    use engine::types::ability::AbilityCost;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let nissa = s
        .add_planeswalker_from_oracle(P0, "Nissa, Steward of Elements", "Nissa", 4, NISSA_STEWARD)
        .as_planeswalker_with_loyalty("Nissa", 4)
        .id();
    s.with_library_top(P0, &["Fundo"]);
    let card = match top {
        NissaTop::Land => s.add_land_to_library_top(P0, "Floresta").id(),
        NissaTop::Creature { mana_value } => s
            .add_creature_to_library_top(P0, "Fera", 3, 3)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: mana_value,
            })
            .id(),
    };
    let mut runner = s.build();
    let index = runner.state().objects[&nissa]
        .abilities
        .iter()
        .position(|a| matches!(a.cost, Some(AbilityCost::Loyalty { amount: 0 })))
        .expect("[0]");
    runner
        .act(GameAction::ActivateAbility {
            source_id: nissa,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa o [0]");
    drive_preferring(&mut runner, card);
    let st = runner.state();
    (st.objects[&card].zone, st.objects[&nissa].loyalty)
}

/// CR 608.2c: the gate is "a land card OR a creature card with mana value ≤ Nissa's
/// loyalty" — a 4-mana-value creature with 4 loyalty counters on Nissa qualifies.
#[test]
fn nissa_steward_zero_puts_a_creature_within_her_loyalty_onto_the_battlefield() {
    assert_eq!(
        nissa_zero(NissaTop::Creature { mana_value: 4 }),
        (Zone::Battlefield, Some(4))
    );
}

/// CR 608.2c: the land disjunct carries no mana-value limit.
#[test]
fn nissa_steward_zero_puts_a_land_onto_the_battlefield() {
    assert_eq!(nissa_zero(NissaTop::Land), (Zone::Battlefield, Some(4)));
}

/// Controle: a creature whose mana value exceeds her loyalty stays on top.
#[test]
fn nissa_steward_zero_leaves_a_creature_above_her_loyalty_in_the_library() {
    assert_eq!(
        nissa_zero(NissaTop::Creature { mana_value: 5 }),
        (Zone::Library, Some(4))
    );
}

/// Activates Nissa's [−6] (6 loyalty) aimed at two tapped lands P0 controls; a third
/// land stays untargeted. Returns, for each land: (untapped, creature, land, P/T,
/// flying and haste).
fn nissa_minus_six() -> Vec<(bool, bool, bool, (i32, i32), bool)> {
    use engine::types::ability::{AbilityCost, TargetRef};
    use engine::types::card_type::CoreType;
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let nissa = s
        .add_planeswalker_from_oracle(P0, "Nissa, Steward of Elements", "Nissa", 6, NISSA_STEWARD)
        .as_planeswalker_with_loyalty("Nissa", 6)
        .id();
    let lands: Vec<ObjectId> = ["Floresta", "Ilha", "Planície"]
        .iter()
        .map(|name| s.add_land(P0, name).id())
        .collect();
    let mut runner = s.build();
    for land in &lands {
        runner.state_mut().objects.get_mut(land).unwrap().tapped = true;
    }
    let index = runner.state().objects[&nissa]
        .abilities
        .iter()
        .position(|a| matches!(a.cost, Some(AbilityCost::Loyalty { amount: -6 })))
        .expect("[−6]");
    runner
        .act(GameAction::ActivateAbility {
            source_id: nissa,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa o [−6]");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(lands[0]), TargetRef::Object(lands[1])],
            })
            .expect("escolhe os dois terrenos");
    }
    drive_preferring(&mut runner, lands[0]);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let st = runner.state();
    lands
        .iter()
        .map(|land| {
            let obj = &st.objects[land];
            (
                !obj.tapped,
                obj.card_types.core_types.contains(&CoreType::Creature),
                obj.card_types.core_types.contains(&CoreType::Land),
                (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0)),
                obj.has_keyword(&Keyword::Flying) && obj.has_keyword(&Keyword::Haste),
            )
        })
        .collect()
}

/// CR 205.1b + CR 613.1d: "They become 5/5 Elemental creatures … They're still
/// lands" lands on the two target lands, which keep the land type; the third land,
/// not targeted, is untouched.
#[test]
fn nissa_steward_minus_six_animates_the_two_target_lands_that_stay_lands() {
    assert_eq!(
        nissa_minus_six(),
        vec![
            (true, true, true, (5, 5), true),
            (true, true, true, (5, 5), true),
            (false, false, true, (0, 0), false),
        ]
    );
}

const RAMPAGING_GEODERM: &str = "Trample, haste\nWhenever you attack, target attacking creature gets +1/+1 until end of turn. If it's attacking a battle, put a +1/+1 counter on it instead.";

/// Rampaging Geoderm (3/3) attacks P1 or a Siege that P1 protects. Returns (its
/// +1/+1 counters, its power) once the attack trigger has resolved.
fn rampaging_geoderm(at_battle: bool) -> (u32, Option<i32>) {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::ChosenAttribute;
    use engine::types::card_type::CoreType;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let geoderm = s
        .add_creature_from_oracle(P0, "Rampaging Geoderm", 3, 3, RAMPAGING_GEODERM)
        .id();
    let siege = s.add_creature(P0, "Cerco", 0, 0).id();
    let mut runner = s.build();
    {
        let obj = runner.state_mut().objects.get_mut(&siege).unwrap();
        obj.card_types.core_types = vec![CoreType::Battle];
        obj.card_types.subtypes = vec!["Siege".to_string()];
        obj.base_card_types = obj.card_types.clone();
        obj.power = None;
        obj.toughness = None;
        obj.base_power = None;
        obj.base_toughness = None;
        obj.defense = Some(5);
        obj.base_defense = Some(5);
        obj.counters.insert(CounterType::Defense, 5);
        obj.chosen_attributes.push(ChosenAttribute::Player(P1));
    }
    runner.advance_to_combat();
    let target = if at_battle {
        AttackTarget::Battle(siege)
    } else {
        AttackTarget::Player(P1)
    };
    runner
        .declare_attackers(&[(geoderm, target)])
        .expect("o Geoderm ataca");
    drive_preferring(&mut runner, geoderm);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let obj = &runner.state().objects[&geoderm];
    (
        obj.counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        obj.power,
    )
}

/// CR 506.3 + CR 614.1a: attacking a battle, the +1/+1 counter replaces the
/// until-end-of-turn pump — one counter, power 4.
#[test]
fn rampaging_geoderm_attacking_a_battle_gets_a_counter_instead() {
    assert_eq!(rampaging_geoderm(true), (1, Some(4)));
}

/// Controle: attacking a player, it only gets +1/+1 until end of turn.
#[test]
fn rampaging_geoderm_attacking_a_player_gets_the_pump() {
    assert_eq!(rampaging_geoderm(false), (0, Some(4)));
}

const CUT_SHORT: &str =
    "Convoke\nDestroy target planeswalker that was activated this turn or tapped creature.";

/// What stands on the battlefield when P0 casts Cut Short.
enum CutShortBoard {
    /// P0's planeswalker, after (`true`) or without (`false`) activating its +1.
    Planeswalker { activated: bool },
    /// P1's creature, tapped (`true`) or untapped (`false`).
    Creature { tapped: bool },
}

/// Casts Cut Short against the only permanent on `board`. Returns (whether the
/// spell could be cast, that permanent's zone afterwards).
fn cut_short(board: CutShortBoard) -> (bool, Zone) {
    use engine::types::ability::AbilityCost;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let (permanent, planeswalker_activated, creature_tapped) = match board {
        CutShortBoard::Planeswalker { activated } => (
            s.add_planeswalker_from_oracle(P0, "Teyo", "Teyo", 4, "+1: You gain 1 life.")
                .as_planeswalker_with_loyalty("Teyo", 4)
                .id(),
            activated,
            false,
        ),
        CutShortBoard::Creature { tapped } => {
            (s.add_creature(P1, "Urso", 2, 2).id(), false, tapped)
        }
    };
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Cut Short", true, CUT_SHORT)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&permanent)
        .unwrap()
        .tapped = creature_tapped;
    if planeswalker_activated {
        let index = runner.state().objects[&permanent]
            .abilities
            .iter()
            .position(|a| matches!(a.cost, Some(AbilityCost::Loyalty { amount: 1 })))
            .expect("+1");
        runner
            .act(GameAction::ActivateAbility {
                source_id: permanent,
                ability_index: index,
                payment_mode: Default::default(),
            })
            .expect("ativa o +1");
        resolve_stack(&mut runner);
    }
    let cast = try_cast(&mut runner, spell);
    resolve_stack(&mut runner);
    (cast, runner.state().objects[&permanent].zone)
}

/// CR 602.2: a planeswalker whose ability was activated this turn is a legal target
/// and is destroyed.
#[test]
fn cut_short_destroys_a_planeswalker_activated_this_turn() {
    assert_eq!(
        cut_short(CutShortBoard::Planeswalker { activated: true }),
        (true, Zone::Graveyard)
    );
}

/// Controle: a planeswalker that wasn't activated this turn is no legal target.
#[test]
fn cut_short_cannot_target_a_planeswalker_not_activated_this_turn() {
    assert_eq!(
        cut_short(CutShortBoard::Planeswalker { activated: false }),
        (false, Zone::Battlefield)
    );
}

/// CR 115.1a + CR 110.5: the second class — a tapped creature — is destroyed too.
#[test]
fn cut_short_destroys_a_tapped_creature() {
    assert_eq!(
        cut_short(CutShortBoard::Creature { tapped: true }),
        (true, Zone::Graveyard)
    );
}

/// Controle: an untapped creature is no legal target.
#[test]
fn cut_short_cannot_target_an_untapped_creature() {
    assert_eq!(
        cut_short(CutShortBoard::Creature { tapped: false }),
        (false, Zone::Battlefield)
    );
}

const GRACEFUL_REPRIEVE: &str = "When target creature dies this turn, return that card to the battlefield under its owner's control.";

/// Casts the zero-cost instant `spell` aimed at `target`, then resolves the stack.
fn cast_aimed_and_resolve(runner: &mut GameRunner, spell: ObjectId, target: ObjectId) {
    use engine::types::ability::TargetRef;
    assert!(try_cast(runner, spell), "conjura");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(target)],
            })
            .expect("escolhe o alvo");
    }
    resolve_stack(runner);
}

/// P0 casts Graceful Reprieve on a 2/2 that `owner` controls, then destroys that
/// creature (`destroy_reprieved`) or P0's other 2/2. Returns (the destroyed
/// creature's zone, its controller).
fn graceful_reprieve(owner: PlayerId, destroy_reprieved: bool) -> (Zone, PlayerId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let reprieved = s.add_creature(owner, "Urso", 2, 2).id();
    let other = s.add_creature(P0, "Lobo", 2, 2).id();
    let reprieve = s
        .add_spell_to_hand_from_oracle(P0, "Graceful Reprieve", true, GRACEFUL_REPRIEVE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let destroy = s
        .add_spell_to_hand_from_oracle(P0, "Ruína", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    cast_aimed_and_resolve(&mut runner, reprieve, reprieved);
    let victim = if destroy_reprieved { reprieved } else { other };
    cast_aimed_and_resolve(&mut runner, destroy, victim);
    let card = &runner.state().objects[&victim];
    (card.zone, card.controller)
}

/// CR 115.1a + CR 603.7a: the spell targets the creature as it is cast; when that
/// creature dies this turn, the delayed trigger returns the card.
#[test]
fn graceful_reprieve_returns_the_target_creature_when_it_dies() {
    assert_eq!(graceful_reprieve(P0, true), (Zone::Battlefield, P0));
}

/// CR 603.7c: "under its owner's control" — an opponent's creature comes back
/// under that opponent's control.
#[test]
fn graceful_reprieve_returns_an_opponents_creature_under_its_owner() {
    assert_eq!(graceful_reprieve(P1, true), (Zone::Battlefield, P1));
}

/// Controle: another creature dying doesn't trigger the reprieve.
#[test]
fn graceful_reprieve_ignores_another_creature_dying() {
    assert_eq!(graceful_reprieve(P0, false), (Zone::Graveyard, P0));
}

const JOLLY_GERBILS: &str = "Whenever you give a gift, draw a card.";

/// A Gift a card instant used as the gift vehicle.
const GIFT_INSTANT: &str = "Gift a card (You may promise an opponent a gift as you cast this spell. If you do, they draw a card before its other effects.)\nYou gain 2 life.";

/// P0 controls Jolly Gerbils and casts the gift instant, promising the gift
/// (`promise`) or not. Returns (P0's hand size change, P1's hand size change, P0's
/// life change), the cast instant included in P0's change.
fn jolly_gerbils(promise: bool) -> (i64, i64, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Jolly Gerbils", 2, 3, JOLLY_GERBILS);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Presente", true, GIFT_INSTANT)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let before = (
        hand_size(&runner, P0) as i64,
        hand_size(&runner, P1) as i64,
        life(&runner, P0),
    );
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..80 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost {
                index: usize::from(!promise),
            },
            WaitingFor::ChooseGiftRecipient { candidates, .. } => GameAction::ChooseGiftRecipient {
                opponent: candidates[0],
            },
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                GameAction::PassPriority
            }
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    (
        hand_size(&runner, P0) as i64 - before.0,
        hand_size(&runner, P1) as i64 - before.1,
        life(&runner, P0) - before.2,
    )
}

/// CR 702.174c: a gift-promised instant P0 controls resolving is P0 giving a gift,
/// so Jolly Gerbils draws (the instant left the hand: net 0), and P1 draws the gift.
#[test]
fn jolly_gerbils_draws_when_you_give_a_gift() {
    assert_eq!(jolly_gerbils(true), (0, 1, 2));
}

/// Controle: without the promise no gift is given and Gerbils doesn't draw.
#[test]
fn jolly_gerbils_does_not_draw_without_the_promise() {
    assert_eq!(jolly_gerbils(false), (-1, 0, 2));
}

const ADARKAR_VALKYRIE: &str = "Flying, vigilance\n{T}: When target creature other than this creature dies this turn, return that card to the battlefield under your control.";

/// P0 activates Adarkar Valkyrie aimed at P1's 2/2, then destroys it. Returns (the
/// 2/2's zone, its controller).
fn adarkar_valkyrie() -> (Zone, PlayerId) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let valkyrie = s
        .add_creature_from_oracle(P0, "Adarkar Valkyrie", 3, 5, ADARKAR_VALKYRIE)
        .id();
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    let destroy = s
        .add_spell_to_hand_from_oracle(P0, "Ruína", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let index = runner.state().objects[&valkyrie]
        .abilities
        .iter()
        .position(|a| a.cost.is_some())
        .expect("{T}");
    runner
        .act(GameAction::ActivateAbility {
            source_id: valkyrie,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(bear)],
            })
            .expect("escolhe o urso");
    }
    resolve_stack(&mut runner);
    cast_aimed_and_resolve(&mut runner, destroy, bear);
    let card = &runner.state().objects[&bear];
    (card.zone, card.controller)
}

/// CR 602.2b + CR 603.7a: the activation targets the creature; when it dies this
/// turn the card returns under the Valkyrie's controller.
#[test]
fn adarkar_valkyrie_returns_the_target_under_your_control() {
    assert_eq!(adarkar_valkyrie(), (Zone::Battlefield, P0));
}

const KERANOS_REVEAL: &str = "Reveal the first card you draw on each of your turns. Whenever you reveal a land card this way, draw a card. Whenever you reveal a nonland card this way, Keranos deals 3 damage to any target.";

const PRIMITIVE_ETCHINGS: &str =
    "Reveal the first card you draw each turn. Whenever you reveal a creature card this way, draw a card.";

/// One card on top of P0's library: a land or a creature.
#[derive(Clone, Copy)]
enum Top {
    Land,
    Creature,
}

/// P0 controls the reveal-first-draw enchantment (`text`, named `name`) and
/// casts, at instant speed during `active`'s main phase, "Draw `draws` cards."
/// with `top` on top of the library (more creatures below). Returns (P0's hand
/// change, P1's life change, cards revealed), the cast instant counted in P0's
/// hand change.
fn reveal_first_draw(
    name: &str,
    text: &str,
    active: PlayerId,
    draws: u32,
    top: &[Top],
) -> (i64, i32, usize) {
    use engine::types::events::GameEvent;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, name, text);
    s.with_library_top(P0, &["F1", "F2", "F3", "F4"]);
    for (i, card) in top.iter().enumerate().rev() {
        let label = format!("T{i}");
        match card {
            Top::Land => {
                s.add_land_to_library_top(P0, &label);
            }
            Top::Creature => {
                s.add_creature_to_library_top(P0, &label, 2, 2);
            }
        }
    }
    let draw_text = if draws == 1 {
        "Draw a card.".to_string()
    } else {
        format!("Draw {draws} cards.")
    };
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Compra", true, &draw_text)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        state.active_player = active;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    let before = (hand_size(&runner, P0) as i64, life(&runner, P1));
    assert!(try_cast(&mut runner, spell), "conjura a compra");
    let mut revealed = 0;
    for _ in 0..80 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Player(P1)),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        let result = runner.act(action).expect("ação aceita");
        revealed += result
            .events
            .iter()
            .filter(|e| matches!(e, GameEvent::CardsRevealed { .. }))
            .count();
    }
    (
        hand_size(&runner, P0) as i64 - before.0,
        life(&runner, P1) - before.1,
        revealed,
    )
}

/// CR 701.20a + CR 121.1: on Keranos's controller's turn the first draw is
/// revealed; a land draws one more card.
#[test]
fn keranos_first_draw_land_draws_a_card() {
    assert_eq!(
        reveal_first_draw(
            "Keranos, God of Storms",
            KERANOS_REVEAL,
            P0,
            1,
            &[Top::Land]
        ),
        (1, 0, 1)
    );
}

/// A nonland first draw deals 3 damage instead.
#[test]
fn keranos_first_draw_nonland_deals_three_damage() {
    assert_eq!(
        reveal_first_draw(
            "Keranos, God of Storms",
            KERANOS_REVEAL,
            P0,
            1,
            &[Top::Creature]
        ),
        (0, -3, 1)
    );
}

/// Controle: on an opponent's turn Keranos neither reveals nor triggers.
#[test]
fn keranos_ignores_draws_on_an_opponents_turn() {
    assert_eq!(
        reveal_first_draw(
            "Keranos, God of Storms",
            KERANOS_REVEAL,
            P1,
            1,
            &[Top::Creature]
        ),
        (0, 0, 0)
    );
}

/// Controle: only the first draw is revealed — the second card (a land) of
/// "Draw two cards" draws nothing more.
#[test]
fn keranos_only_the_first_draw_counts() {
    assert_eq!(
        reveal_first_draw(
            "Keranos, God of Storms",
            KERANOS_REVEAL,
            P0,
            2,
            &[Top::Creature, Top::Land]
        ),
        (1, -3, 1)
    );
}

/// CR 701.20a + CR 121.1: Primitive Etchings reveals on every turn — a creature
/// first draw on an opponent's turn draws a card.
#[test]
fn primitive_etchings_creature_first_draw_draws_on_any_turn() {
    assert_eq!(
        reveal_first_draw(
            "Primitive Etchings",
            PRIMITIVE_ETCHINGS,
            P1,
            1,
            &[Top::Creature]
        ),
        (1, 0, 1)
    );
}

/// Controle: a land first draw is revealed but doesn't match "creature card".
#[test]
fn primitive_etchings_land_first_draw_reveals_only() {
    assert_eq!(
        reveal_first_draw(
            "Primitive Etchings",
            PRIMITIVE_ETCHINGS,
            P0,
            1,
            &[Top::Land]
        ),
        (0, 0, 1)
    );
}

const FONT_OF_AGONIES: &str = "Whenever you pay life, put that many blood counters on this enchantment.\n{1}{B}, Remove four blood counters from this enchantment: Destroy target creature.";

/// P0 controls Font of Agonies and an artifact whose ability is `artifact_text`
/// (activated once, at no mana cost). Returns (blood counters on the Font, P0's
/// life change).
fn font_of_agonies(artifact_text: &str) -> (u32, i32) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let font = s
        .add_enchantment_from_oracle(P0, "Font of Agonies", FONT_OF_AGONIES)
        .id();
    let artifact = s
        .add_artifact_from_oracle(P0, "Relicário", artifact_text)
        .id();
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    let mut runner = s.build();
    let before = life(&runner, P0);
    assert!(activate(&mut runner, artifact, 0), "ativa o artefato");
    resolve_stack(&mut runner);
    let counters = runner.state().objects[&font]
        .counters
        .get(&CounterType::Generic("blood".to_string()))
        .copied()
        .unwrap_or(0);
    (counters, life(&runner, P0) - before)
}

/// CR 119.4: paying 3 life as a cost puts three blood counters on the Font.
#[test]
fn font_of_agonies_counts_the_life_you_pay() {
    assert_eq!(font_of_agonies("Pay 3 life: Draw a card."), (3, -3));
}

/// Controle: losing life without paying it is no payment.
#[test]
fn font_of_agonies_ignores_life_lost_without_paying() {
    assert_eq!(font_of_agonies("{0}: You lose 3 life."), (0, -3));
}

const FALL_OF_CAIR_ANDROS: &str = "Whenever a creature an opponent controls is dealt excess noncombat damage, amass Orcs X, where X is that excess damage. (Put X +1/+1 counters on an Army you control. It's also an Orc. If you don't control an Army, create a 0/0 black Orc Army creature token first.)\n{7}{R}: This enchantment deals 7 damage to target creature.";

/// P0 controls Fall of Cair Andros and casts "deals `damage` damage to target
/// creature" at P1's 2/2. Returns the +1/+1 counters on P0's Army (None: no Army).
fn fall_of_cair_andros(damage: u32) -> Option<u32> {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Fall of Cair Andros", FALL_OF_CAIR_ANDROS);
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Choque",
            true,
            &format!("This spell deals {damage} damage to target creature."),
        )
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    cast_aimed_and_resolve(&mut runner, spell, bear);
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .find(|obj| obj.controller == P0 && obj.card_types.subtypes.iter().any(|t| t == "Army"))
        .map(|army| {
            army.counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0)
        })
}

/// CR 120.10 + CR 701.47a: 5 damage to a 2/2 is 3 excess — amass Orcs 3.
#[test]
fn fall_of_cair_andros_amasses_the_excess_damage() {
    assert_eq!(fall_of_cair_andros(5), Some(3));
}

/// Controle: exactly lethal damage is no excess, so nothing is amassed.
#[test]
fn fall_of_cair_andros_ignores_damage_without_excess() {
    assert_eq!(fall_of_cair_andros(2), None);
}

const ENHANCED_SURVEILLANCE: &str = "You may look at an additional two cards each time you surveil.\nExile this enchantment: Shuffle your graveyard into your library.";

/// P0 controls `copies` Enhanced Surveillance and casts "Surveil 1." with ten
/// cards in the library. Returns how many cards the surveil choice shows.
fn enhanced_surveillance(copies: usize) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for i in 0..copies {
        s.add_enchantment_from_oracle(
            P0,
            &format!("Enhanced Surveillance {i}"),
            ENHANCED_SURVEILLANCE,
        );
    }
    for i in 0..10 {
        s.add_card_to_library_top(P0, &format!("Carta {i}"));
    }
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Vigia", true, "Surveil 1.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::SurveilChoice { cards, .. } => return cards.len(),
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("escolha inesperada: {other:?}"),
        }
    }
    panic!("o vigiar não pediu escolha");
}

/// CR 701.25b: Surveil 1 looks at 1 + 2 cards; two copies add up (1 + 4).
#[test]
fn enhanced_surveillance_looks_at_two_more_cards_per_copy() {
    assert_eq!(enhanced_surveillance(1), 3);
    assert_eq!(enhanced_surveillance(2), 5);
}

/// Controle: without the enchantment Surveil 1 looks at one card.
#[test]
fn surveil_without_enhanced_surveillance_looks_at_one_card() {
    assert_eq!(enhanced_surveillance(0), 1);
}

const TORALF: &str = "Trample\nWhenever a creature or planeswalker an opponent controls is dealt excess noncombat damage, Toralf deals damage equal to the excess to any target other than that permanent.";

/// P0 controls Toralf, God of Fury and casts "deals 5 damage to target
/// creature" at P1's indestructible 2/2 (3 excess, and it survives). Toralf's
/// trigger targets P1. Returns (the 2/2 was offered as the trigger's target,
/// P1's life change).
fn toralf_excess_to_any_other_target() -> (bool, i32) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Toralf, God of Fury", 5, 4, TORALF);
    let wall = s.add_creature(P1, "Muralha", 2, 2).indestructible().id();
    let spell = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Choque",
            true,
            "This spell deals 5 damage to target creature.",
        )
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let before = life(&runner, P1);
    assert!(try_cast(&mut runner, spell), "conjura");
    let mut offered_wall = None;
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Object(wall)],
            },
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                offered_wall = Some(
                    target_slots
                        .iter()
                        .any(|slot| slot.legal_targets.contains(&TargetRef::Object(wall))),
                );
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    (
        offered_wall.expect("o gatilho de Toralf pede um alvo"),
        life(&runner, P1) - before,
    )
}

/// CR 120.10 + CR 115.1: 5 damage to a 2/2 is 3 excess; Toralf deals 3 to the
/// chosen target, and "other than that permanent" keeps the damaged creature
/// out of the legal targets.
#[test]
fn toralf_deals_the_excess_to_another_target() {
    assert_eq!(toralf_excess_to_any_other_target(), (false, -3));
}

const GIMLI: &str = "Gimli has indestructible as long as two or more creatures died under your control this turn.\nWhenever another creature you control dies, put a +1/+1 counter on Gimli. When this ability resolves for the third time this turn, Gimli fights up to one target creature you don't control.";

/// P0 controls Gimli, Mournful Avenger (3/2) and three 1/1s; P1 controls a 4/4.
/// P0 destroys `deaths` of the 1/1s one at a time. Returns (+1/+1 counters on
/// Gimli, the 4/4 is still on the battlefield).
fn gimli(deaths: usize) -> (u32, bool) {
    use engine::types::ability::TargetRef;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let gimli = s
        .add_creature_from_oracle(P0, "Gimli, Mournful Avenger", 3, 2, GIMLI)
        .id();
    let fodder: Vec<ObjectId> = (0..3)
        .map(|i| s.add_creature(P0, &format!("Soldado {i}"), 1, 1).id())
        .collect();
    let giant = s.add_creature(P1, "Gigante", 4, 4).id();
    let spells: Vec<ObjectId> = (0..deaths)
        .map(|i| {
            s.add_spell_to_hand_from_oracle(
                P0,
                &format!("Ruína {i}"),
                true,
                "Destroy target creature.",
            )
            .with_mana_cost(ManaCost::zero())
            .id()
        })
        .collect();
    let mut runner = s.build();
    for (spell, victim) in spells.into_iter().zip(fodder) {
        assert!(try_cast(&mut runner, spell), "conjura");
        for _ in 0..60 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(victim)],
                },
                WaitingFor::TriggerTargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(giant)),
                },
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                _ => engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal"),
            };
            runner.act(action).expect("ação aceita");
        }
    }
    let state = runner.state();
    (
        state.objects[&gimli]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        state.battlefield.contains(&giant),
    )
}

/// CR 603.12 + CR 608.2c: the third resolution this turn makes Gimli (now 6/5)
/// fight the 4/4, which dies.
#[test]
fn gimli_fights_when_the_ability_resolves_for_the_third_time() {
    assert_eq!(gimli(3), (3, false));
}

/// Controle: after only two resolutions Gimli has not fought.
#[test]
fn gimli_does_not_fight_before_the_third_resolution() {
    assert_eq!(gimli(2), (2, true));
}

const ERTHA_JO: &str = "When Ertha Jo enters, create a 1/1 red Mercenary creature token with \"{T}: Target creature you control gets +1/+0 until end of turn. Activate only as a sorcery.\"\nWhenever you activate an ability that targets a creature or player, copy that ability. You may choose new targets for the copy.";

/// P0 controls Ertha Jo, Frontier Mentor and a 2/2 with `ability`, activates it
/// once (targeting the 2/2 when it targets) and lets everything resolve.
/// Returns the 2/2's power and P0's life.
fn ertha_jo(ability: &str) -> (i32, i32) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Ertha Jo, Frontier Mentor", 2, 4, ERTHA_JO);
    let bear = s.add_creature_from_oracle(P0, "Urso", 2, 2, ability).id();
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: bear,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Object(bear)],
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let state = runner.state();
    (
        state.objects[&bear].power.unwrap_or(0),
        state.players[0].life,
    )
}

/// CR 115.9b + CR 707.10: an ability that targets a creature is copied, so the
/// 2/2 gets +1/+0 twice.
#[test]
fn ertha_jo_copies_an_ability_that_targets_a_creature() {
    assert_eq!(
        ertha_jo("{T}: Target creature you control gets +1/+0 until end of turn."),
        (4, 20)
    );
}

/// Controle: an ability with no target is not copied.
#[test]
fn ertha_jo_ignores_an_ability_without_targets() {
    assert_eq!(ertha_jo("{T}: You gain 1 life."), (2, 21));
}

const FIREMINDS_FORESIGHT: &str = "Search your library for an instant card with mana value 3, reveal it, and put it into your hand. Then repeat this process for instant cards with mana values 2 and 1. Then shuffle.";

/// P0 casts Firemind's Foresight with instants of mana value `values` in the
/// library (plus a 3-mana sorcery), taking every card each search offers.
/// Returns how many searches offered a card and the mana values of the cards
/// that reached P0's hand.
fn fireminds_foresight(values: &[u32]) -> (usize, Vec<u32>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Firemind's Foresight", true, FIREMINDS_FORESIGHT)
        .with_mana_cost(ManaCost::zero())
        .id();
    s.add_spell_to_library_top(P0, "Feitiço", false)
        .with_mana_cost(ManaCost::generic(3));
    let mut instants = Vec::new();
    for (i, value) in values.iter().enumerate() {
        let id = s
            .add_spell_to_library_top(P0, &format!("Instantânea {i}"), true)
            .with_mana_cost(ManaCost::generic(*value))
            .id();
        instants.push((id, *value));
    }
    let mut runner = s.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("conjura");
    let mut offers = 0;
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::SearchChoice { cards, .. } => {
                offers += usize::from(!cards.is_empty());
                GameAction::SelectCards {
                    cards: cards.into_iter().take(1).collect(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let state = runner.state();
    let mut in_hand: Vec<u32> = instants
        .iter()
        .filter(|(id, _)| state.objects[id].zone == Zone::Hand)
        .map(|(_, value)| *value)
        .collect();
    in_hand.sort_unstable();
    (offers, in_hand)
}

/// CR 608.2c: the search for mana value 3 is repeated for 2 and then 1, so
/// one instant of each lands in hand and the 4-mana one stays.
#[test]
fn fireminds_foresight_finds_an_instant_of_each_mana_value() {
    assert_eq!(fireminds_foresight(&[4, 3, 2, 1]), (3, vec![1, 2, 3]));
}

/// Controle: with no 2-mana instant, that search finds nothing and the other
/// two still do.
#[test]
fn fireminds_foresight_skips_a_missing_mana_value() {
    assert_eq!(fireminds_foresight(&[4, 3, 1]), (2, vec![1, 3]));
}

const TOUCH_OF_MOONGLOVE: &str = "Target creature you control gets +1/+0 and gains deathtouch until end of turn. Whenever a creature dealt damage by that creature dies this turn, its controller loses 2 life. (Any amount of damage a creature with deathtouch deals to a creature is enough to destroy it.)";
const PINGER: &str = "{T}: This creature deals 1 damage to target creature.";

/// P0 casts Touch of Moonglove on a pinger, then kills P1's 3/3 either with the
/// pinger (`by_the_target`) or with a 3-damage spell. Returns both life totals.
fn touch_of_moonglove(by_the_target: bool) -> (i32, i32) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let pinger = s
        .add_creature_from_oracle(P0, "Atiradora", 1, 1, PINGER)
        .id();
    let victim = s.add_creature(P1, "Vítima", 3, 3).id();
    let touch = s
        .add_spell_to_hand_from_oracle(P0, "Touch of Moonglove", true, TOUCH_OF_MOONGLOVE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let bolt = s
        .add_spell_to_hand_from_oracle(P0, "Raio", true, "Raio deals 3 damage to target creature.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let drive = |runner: &mut GameRunner, target: ObjectId| {
        for _ in 0..40 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(target)],
                },
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                _ => engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal"),
            };
            runner.act(action).expect("ação aceita");
        }
    };
    let card_id = runner.state().objects[&touch].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: touch,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("conjura o Toque");
    drive(&mut runner, pinger);
    if by_the_target {
        runner
            .act(GameAction::ActivateAbility {
                source_id: pinger,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("ativa");
    } else {
        let card_id = runner.state().objects[&bolt].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: bolt,
                card_id,
                targets: vec![],
                payment_mode: Default::default(),
            })
            .expect("conjura o Raio");
    }
    drive(&mut runner, victim);
    let state = runner.state();
    assert_eq!(
        state.objects[&victim].zone,
        Zone::Graveyard,
        "a vítima morreu"
    );
    (state.players[0].life, state.players[1].life)
}

/// CR 603.7c + CR 702.2b: the creature the target dealt damage to dies, so its
/// controller (P1) loses 2 life.
#[test]
fn touch_of_moonglove_makes_the_dead_creatures_controller_lose_two() {
    assert_eq!(touch_of_moonglove(true), (20, 18));
}

/// Controle: a creature killed by another source makes no one lose life.
#[test]
fn touch_of_moonglove_ignores_a_creature_the_target_did_not_damage() {
    assert_eq!(touch_of_moonglove(false), (20, 20));
}

const BILL_POTTS: &str = "Whenever you cast an instant or sorcery spell that targets only Bill Potts or activate an ability that targets only Bill Potts, copy that spell or ability. You may choose new targets for the copy. This ability triggers only once each turn.";

/// P0 controls Bill Potts and a 2/2 with "{T}: Target creature gets +1/+0".
/// When `spell_first`, P0 first casts a +1/+0 instant on Bill. Then P0
/// activates the 2/2's ability on Bill (`on_bill`) or on the 2/2 itself.
/// Returns Bill's and the 2/2's power.
fn bill_potts(spell_first: bool, on_bill: bool) -> (i32, i32) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bill = s
        .add_creature_from_oracle(P0, "Bill Potts", 2, 4, BILL_POTTS)
        .id();
    let bear = s
        .add_creature_from_oracle(
            P0,
            "Urso",
            2,
            2,
            "{T}: Target creature gets +1/+0 until end of turn.",
        )
        .id();
    let instant = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Empurrão",
            true,
            "Target creature gets +1/+0 until end of turn.",
        )
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let drive = |runner: &mut GameRunner, target: ObjectId| {
        for _ in 0..60 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(target)],
                },
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                _ => engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal"),
            };
            runner.act(action).expect("ação aceita");
        }
    };
    if spell_first {
        let card_id = runner.state().objects[&instant].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: instant,
                card_id,
                targets: vec![],
                payment_mode: Default::default(),
            })
            .expect("conjura");
        drive(&mut runner, bill);
    }
    runner
        .act(GameAction::ActivateAbility {
            source_id: bear,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa");
    drive(&mut runner, if on_bill { bill } else { bear });
    let state = runner.state();
    (
        state.objects[&bill].power.unwrap_or(0),
        state.objects[&bear].power.unwrap_or(0),
    )
}

/// CR 115.9c + CR 707.10: an ability that targets only Bill Potts is copied,
/// so Bill gets +1/+0 twice.
#[test]
fn bill_potts_copies_an_ability_that_targets_only_him() {
    assert_eq!(bill_potts(false, true), (4, 2));
}

/// Controle: an ability that targets another creature is not copied.
#[test]
fn bill_potts_ignores_an_ability_that_targets_another_creature() {
    assert_eq!(bill_potts(false, false), (2, 3));
}

/// CR 603.2: "This ability triggers only once each turn" covers both halves:
/// after the instant was copied, the ability that turn is not.
#[test]
fn bill_potts_triggers_once_each_turn_across_spell_and_ability() {
    assert_eq!(bill_potts(true, true), (5, 2));
}

const INVOKE_DESPAIR: &str = "Target opponent sacrifices a creature of their choice. If they can't, they lose 2 life and you draw a card. Then repeat this process for an enchantment and a planeswalker.";

/// P0 casts Invoke Despair at P1, who controls a creature, a planeswalker and
/// (when `with_enchantment`) an enchantment. Returns (P1's life, cards P0
/// drew, P1's permanents left on the battlefield).
fn invoke_despair(with_enchantment: bool) -> (i32, usize, usize) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature(P1, "Urso", 2, 2);
    s.add_planeswalker_from_oracle(P1, "Andarilho", "Teste", 3, "+1: You gain 1 life.");
    if with_enchantment {
        s.add_enchantment_from_oracle(P1, "Encanto", "");
    }
    for _ in 0..3 {
        s.add_spell_to_library_top(P0, "Compra", false);
    }
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Invoke Despair", false, INVOKE_DESPAIR)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let hand_before = hand_size(&runner, P0) - 1;
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Player(P1)],
            },
            WaitingFor::EffectZoneChoice { cards, count, .. } => GameAction::SelectCards {
                cards: cards.into_iter().take(count).collect(),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let state = runner.state();
    let left = state
        .battlefield
        .iter()
        .filter(|id| state.objects[*id].controller == P1)
        .count();
    (
        life(&runner, P1),
        hand_size(&runner, P0) - hand_before,
        left,
    )
}

/// CR 608.2c: the process runs for creature, enchantment and planeswalker in
/// turn; only the missing enchantment costs P1 2 life and draws P0 a card.
#[test]
fn invoke_despair_repeats_the_process_for_each_permanent_type() {
    assert_eq!(invoke_despair(false), (18, 1, 0));
}

/// Controle: with all three types present, every sacrifice happens and no
/// life is lost.
#[test]
fn invoke_despair_with_every_type_only_sacrifices() {
    assert_eq!(invoke_despair(true), (20, 0, 0));
}

const HATE_MIRAGE: &str = "Choose up to two target creatures you don't control. For each of those creatures, create a token that's a copy of that creature. Those tokens gain haste. Exile them at the beginning of the next end step.";

/// P0 casts Hate Mirage at `targets` of P1's two creatures (a 2/2 and a 3/3).
/// Returns (P0's hasty copies after resolution, P0's creatures left after the
/// end step, P1's creatures left after the end step).
fn hate_mirage(targets: usize) -> (usize, usize, usize) {
    use engine::types::ability::TargetRef;
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    let ogre = s.add_creature(P1, "Ogro", 3, 3).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Hate Mirage", false, HATE_MIRAGE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    let chosen: Vec<TargetRef> = [bear, ogre]
        .into_iter()
        .take(targets)
        .map(TargetRef::Object)
        .collect();
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: chosen.clone(),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let creatures_of = |runner: &GameRunner, player: PlayerId| -> Vec<ObjectId> {
        let st = runner.state();
        st.battlefield
            .iter()
            .copied()
            .filter(|id| {
                let o = &st.objects[id];
                o.controller == player
                    && o.card_types
                        .core_types
                        .contains(&engine::types::CoreType::Creature)
            })
            .collect()
    };
    let hasty = creatures_of(&runner, P0)
        .iter()
        .filter(|id| runner.state().objects[*id].has_keyword(&Keyword::Haste))
        .count();
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::End && st.stack.is_empty() && st.delayed_triggers.is_empty() {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueios");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let a = engine::ai_support::legal_actions(st)
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(a).expect("ação aceita");
            }
        }
    }
    (
        hasty,
        creatures_of(&runner, P0).len(),
        creatures_of(&runner, P1).len(),
    )
}

/// CR 707.2 + CR 603.7: one hasty copy per chosen creature; the delayed
/// trigger exiles the two copies, never P1's originals.
#[test]
fn hate_mirage_copies_each_chosen_creature_until_end_step() {
    assert_eq!(hate_mirage(2), (2, 0, 2));
}

/// Controle: one chosen creature makes one copy.
#[test]
fn hate_mirage_with_one_target_copies_only_that_creature() {
    assert_eq!(hate_mirage(1), (1, 0, 2));
}

const OVERCLOCKED_EXCESS: &str = "Whenever this creature deals combat damage to a creature, if that creature was dealt excess damage this turn, you get X {E}, where X is that excess damage.";

/// P0's 5/5 with Overclocked Electromancer's third ability attacks and P1
/// blocks with a creature of `blocker_toughness`. Returns P0's energy.
fn overclocked_electromancer(blocker_toughness: i32) -> u32 {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let lizard = s
        .add_creature_from_oracle(P0, "Overclocked Electromancer", 5, 5, OVERCLOCKED_EXCESS)
        .id();
    let blocker = s.add_creature(P1, "Bloqueador", 1, blocker_toughness).id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(lizard, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    runner
        .declare_blockers(&[(blocker, lizard)])
        .expect("bloqueia");
    runner.combat_damage();
    resolve_stack(&mut runner);
    runner.state().players[0].energy
}

/// CR 120.10: 5 damage to a 2-toughness blocker is 3 excess, so P0 gets 3 {E}.
#[test]
fn overclocked_electromancer_gets_energy_equal_to_the_excess() {
    assert_eq!(overclocked_electromancer(2), 3);
}

/// Controle: 5 damage to a 6-toughness blocker has no excess, so no energy.
#[test]
fn overclocked_electromancer_without_excess_gets_nothing() {
    assert_eq!(overclocked_electromancer(6), 0);
}

// ---------------------------------------------------------------------------
// Hans Eriksson — "Whenever Hans Eriksson attacks, reveal the top card of your
// library. If it's a creature card, put it onto the battlefield tapped and
// attacking defending player or a planeswalker they control. Otherwise, put
// that card into your hand. When you put a creature card onto the battlefield
// this way, it fights Hans Eriksson."
// ---------------------------------------------------------------------------

const HANS_ERIKSSON: &str = "Whenever Hans Eriksson attacks, reveal the top card of your library. If it's a creature card, put it onto the battlefield tapped and attacking defending player or a planeswalker they control. Otherwise, put that card into your hand. When you put a creature card onto the battlefield this way, it fights Hans Eriksson.";

/// Hans (1/4) ataca; o topo do grimório de P0 é um "Urso" 2/3 se `creature`,
/// ou um terreno. Devolve (zona da carta revelada, ela está atacando, dano em
/// Hans, dano na carta).
fn hans_eriksson(creature: bool) -> (Zone, bool, u32, u32) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let hans = s
        .add_creature_from_oracle(P0, "Hans Eriksson", 1, 4, HANS_ERIKSSON)
        .id();
    let top = if creature {
        s.add_creature_to_library_top(P0, "Urso", 2, 3).id()
    } else {
        s.add_land_to_library_top(P0, "Floresta").id()
    };
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(hans, AttackTarget::Player(P1))])
        .expect("ataca");
    resolve_stack(&mut runner);
    let st = runner.state();
    let attacking = st
        .combat
        .as_ref()
        .is_some_and(|c| c.attackers.iter().any(|a| a.object_id == top));
    (
        st.objects[&top].zone,
        attacking,
        st.objects[&hans].damage_marked,
        st.objects[&top].damage_marked,
    )
}

/// CR 603.12 + CR 701.14a: a criatura revelada entra atacando e luta com Hans:
/// o Urso causa 2 a Hans e Hans causa 1 ao Urso.
#[test]
fn hans_eriksson_puts_the_creature_attacking_and_it_fights_hans() {
    assert_eq!(hans_eriksson(true), (Zone::Battlefield, true, 2, 1));
}

/// Controle: um terreno revelado vai para a mão e nada luta (CR 608.2c: o
/// reflexo segue o ramo "Otherwise", que não pôs criatura no campo).
#[test]
fn hans_eriksson_puts_a_land_into_hand_without_a_fight() {
    assert_eq!(hans_eriksson(false), (Zone::Hand, false, 0, 0));
}

// ---------------------------------------------------------------------------
// Kambal, Profiteering Mayor — "Whenever one or more tokens your opponents
// control enter, for each of them, create a tapped token that's a copy of it.
// This ability triggers only once each turn. / Whenever one or more tokens you
// control enter, each opponent loses 1 life and you gain 1 life."
// ---------------------------------------------------------------------------

const KAMBAL_PROFITEERING_MAYOR: &str = "Whenever one or more tokens your opponents control enter, for each of them, create a tapped token that's a copy of it. This ability triggers only once each turn.\nWhenever one or more tokens you control enter, each opponent loses 1 life and you gain 1 life.";

/// P1 controla Kambal; P0 conjura `casts` cópias de "Create two 1/1 white
/// Soldier creature tokens." no mesmo turno. Devolve (Soldiers virados de P1,
/// vida de P0, vida de P1).
fn kambal_profiteering_mayor(casts: usize) -> (usize, i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(
        P1,
        "Kambal, Profiteering Mayor",
        2,
        4,
        KAMBAL_PROFITEERING_MAYOR,
    );
    let spells: Vec<ObjectId> = (0..casts)
        .map(|_| {
            s.add_spell_to_hand_from_oracle(
                P0,
                "Raise the Alarm",
                true,
                "Create two 1/1 white Soldier creature tokens.",
            )
            .with_mana_cost(ManaCost::generic(1))
            .id()
        })
        .collect();
    s.with_mana_pool(
        P0,
        (0..casts)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = s.build();
    for spell in spells {
        runner.cast(spell).resolve();
        runner.advance_until_stack_empty();
    }
    let st = runner.state();
    let copies = st
        .battlefield
        .iter()
        .filter(|id| {
            let o = &st.objects[*id];
            o.name == "Soldier" && o.controller == P1 && o.tapped && o.is_token
        })
        .count();
    (copies, life(&runner, P0), life(&runner, P1))
}

/// CR 603.2c + CR 707.2: uma cópia virada de cada ficha do lote; as duas
/// cópias entrando sob P1 disparam a segunda habilidade uma vez (um lote):
/// P0 perde 1 e P1 ganha 1.
#[test]
fn kambal_copies_each_opponent_token_and_drains_once() {
    assert_eq!(kambal_profiteering_mayor(1), (2, 19, 21));
}

/// Controle: o segundo lote de fichas do oponente no mesmo turno
/// não é copiado ("triggers only once each turn"), e sem fichas novas de P1 não
/// há nova drenagem.
#[test]
fn kambal_copies_only_the_first_batch_each_turn() {
    assert_eq!(kambal_profiteering_mayor(2), (2, 19, 21));
}

// ---------------------------------------------------------------------------
// Aegar, the Freezing Flame — "Whenever a creature or planeswalker an opponent
// controls is dealt excess damage, if a Giant, Wizard, or spell you controlled
// dealt damage to it this turn, draw a card."
// ---------------------------------------------------------------------------

const AEGAR_THE_FREEZING_FLAME: &str = "Whenever a creature or planeswalker an opponent controls is dealt excess damage, if a Giant, Wizard, or spell you controlled dealt damage to it this turn, draw a card.";

/// P0 controla Aegar; um "Ogro" 2/2 de P1 recebe 3 de dano de uma mágica de
/// P0 (`by_spell`) ou da habilidade de um artefato de P0. Devolve (cartas que
/// P0 comprou, zona do Ogro).
fn aegar_the_freezing_flame(by_spell: bool) -> (usize, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(
        P0,
        "Aegar, the Freezing Flame",
        3,
        3,
        AEGAR_THE_FREEZING_FLAME,
    );
    let ogre = s.add_creature(P1, "Ogro", 2, 2).id();
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    let shock = by_spell.then(|| {
        s.add_spell_to_hand_from_oracle(
            P0,
            "Choque",
            true,
            "Choque deals 3 damage to target creature.",
        )
        .with_mana_cost(ManaCost::generic(1))
        .id()
    });
    let wand = (!by_spell).then(|| {
        s.add_artifact_from_oracle(
            P0,
            "Varinha",
            "{T}: This artifact deals 3 damage to target creature.",
        )
        .id()
    });
    let mut runner = s.build();
    let before = hand_size(&runner, P0);
    if let Some(shock) = shock {
        give_mana(&mut runner, 0, &[ManaType::Colorless]);
        runner.cast(shock).target_object(ogre).resolve();
    }
    if let Some(wand) = wand {
        runner.activate(wand, 0).target_object(ogre).resolve();
    }
    resolve_stack(&mut runner);
    let drawn = hand_size(&runner, P0) + usize::from(by_spell) - before;
    (drawn, runner.state().objects[&ogre].zone)
}

/// CR 120.10 + CR 603.4: 3 de dano de uma mágica de P0 num 2/2 são excedentes,
/// e a mágica é de P0: Aegar compra uma carta, mesmo com o Ogro já morto
/// quando a condição é conferida de novo.
#[test]
fn aegar_draws_when_your_spell_dealt_the_excess_damage() {
    assert_eq!(aegar_the_freezing_flame(true), (1, Zone::Graveyard));
}

/// Controle (CR 608.2i + CR 112.1): o dano da habilidade de um artefato de P0
/// não vem de Gigante, Mago nem mágica, então não há compra.
#[test]
fn aegar_does_not_draw_for_an_artifact_ability() {
    assert_eq!(aegar_the_freezing_flame(false), (0, Zone::Graveyard));
}

// ---------------------------------------------------------------------------
// Jin Sakai, Ghost of Tsushima — "Whenever a creature you control attacks a
// player, if no other creatures are attacking that player, choose one —
// • Standoff — It gains double strike until end of turn.
// • Ghost — It can't be blocked this turn."
// ---------------------------------------------------------------------------

const JIN_SAKAI: &str = "Whenever Jin Sakai deals combat damage to a player, draw a card.\nWhenever a creature you control attacks a player, if no other creatures are attacking that player, choose one —\n• Standoff — It gains double strike until end of turn.\n• Ghost — It can't be blocked this turn.";

/// P0 controla Jin Sakai e um "Urso" 2/2; o Urso ataca P1, e Jin também se
/// `jin_attacks`. Resolve a pilha escolhendo o primeiro modo (Standoff).
/// Devolve (Urso tem golpe duplo, Jin tem golpe duplo).
fn jin_sakai(jin_attacks: bool) -> (bool, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let jin = s
        .add_creature_from_oracle(P0, "Jin Sakai, Ghost of Tsushima", 2, 4, JIN_SAKAI)
        .id();
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let mut runner = s.build();
    runner.advance_to_combat();
    let mut attackers = vec![(bear, AttackTarget::Player(P1))];
    if jin_attacks {
        attackers.push((jin, AttackTarget::Player(P1)));
    }
    runner.declare_attackers(&attackers).expect("ataca");
    resolve_stack(&mut runner);
    let st = runner.state();
    let double = |id| st.objects[&id].has_keyword(&Keyword::DoubleStrike);
    (double(bear), double(jin))
}

/// CR 506.6 + CR 603.4: o Urso ataca P1 sozinho, então o gatilho resolve e o
/// modo Standoff lhe dá golpe duplo.
#[test]
fn jin_sakai_gives_the_lone_attacker_its_mode() {
    assert_eq!(jin_sakai(false), (true, false));
}

/// Controle: com Jin também atacando P1, nenhum dos dois ataca aquele jogador
/// sozinho, e ninguém ganha golpe duplo.
#[test]
fn jin_sakai_does_nothing_when_two_creatures_attack_that_player() {
    assert_eq!(jin_sakai(true), (false, false));
}

// ---------------------------------------------------------------------------
// Lucy MacLean, Positively Armed — "Golden Rule — Whenever a token enters, you
// may have target player other than its controller create a token that's a
// copy of it, then you draw a card if an opponent created a token this way. Do
// this only once each turn."
// ---------------------------------------------------------------------------

const LUCY_MACLEAN: &str = "Golden Rule — Whenever a token enters, you may have target player other than its controller create a token that's a copy of it, then you draw a card if an opponent created a token this way. Do this only once each turn.";

/// `owner` controla Lucy; P0 conjura `casts` cópias de "Create a 1/1 white
/// Soldier creature token." no mesmo turno, e o "you may" de Lucy recebe
/// `accept`. Devolve (Soldiers de P0, Soldiers de P1, cartas compradas pelo
/// dono de Lucy).
fn lucy_maclean(owner: PlayerId, casts: usize, accept: bool) -> (usize, usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(owner, "Lucy MacLean, Positively Armed", 3, 5, LUCY_MACLEAN);
    for i in 0..4 {
        s.add_card_to_library_top(owner, &format!("Fundo {i}"));
    }
    let spells: Vec<ObjectId> = (0..casts)
        .map(|_| {
            s.add_spell_to_hand_from_oracle(
                P0,
                "Soldado",
                true,
                "Create a 1/1 white Soldier creature token.",
            )
            .with_mana_cost(ManaCost::generic(1))
            .id()
        })
        .collect();
    s.with_mana_pool(
        P0,
        (0..casts)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = s.build();
    let before = hand_size(&runner, owner);
    for spell in spells {
        runner.cast(spell).commit();
        for _ in 0..40 {
            match runner.state().waiting_for.clone() {
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => {
                    runner.act(GameAction::PassPriority).expect("passa");
                }
                _ => {
                    let actions = engine::ai_support::legal_actions(runner.state());
                    let pick = actions
                        .iter()
                        .find(|a| *a == &GameAction::DecideOptionalEffect { accept })
                        .or_else(|| actions.first())
                        .cloned()
                        .expect("há uma ação legal");
                    runner.act(pick).expect("responde");
                }
            }
        }
    }
    let st = runner.state();
    let soldiers = |p| {
        st.battlefield
            .iter()
            .filter(|id| {
                let o = &st.objects[*id];
                o.name == "Soldier" && o.controller == p && o.is_token
            })
            .count()
    };
    let spent = if owner == P0 { casts } else { 0 };
    (
        soldiers(P0),
        soldiers(P1),
        hand_size(&runner, owner) + spent - before,
    )
}

/// CR 115.1 + CR 111.2 + CR 608.2c: a ficha de P0 entra; o único alvo legal é
/// P1 (não o controlador dela), P1 cria a cópia, e como um oponente criou a
/// ficha, P0 compra.
#[test]
fn lucy_has_the_opponent_copy_your_token_and_draws() {
    assert_eq!(lucy_maclean(P0, 1, true), (1, 1, 1));
}

/// Controle: com Lucy em P1, a ficha de P0 entra; o único alvo legal é P1, o
/// próprio dono de Lucy, que cria a cópia e não compra (quem criou não é
/// oponente). "Do this only once each turn": a segunda ficha no mesmo turno
/// não é copiada.
#[test]
fn lucy_copies_for_you_without_a_draw_and_only_once_a_turn() {
    assert_eq!(lucy_maclean(P1, 2, true), (2, 1, 0));
}

/// Controle: recusar o "you may" não cria cópia nem compra, embora a ficha
/// que disparou Lucy seja de um oponente.
#[test]
fn lucy_declined_creates_nothing_and_draws_nothing() {
    assert_eq!(lucy_maclean(P1, 1, false), (1, 0, 0));
    assert_eq!(lucy_maclean(P0, 1, false), (1, 0, 0));
}

// ---------------------------------------------------------------------------
// Discerning Taste — "Look at the top four cards of your library. Put one of
// them into your hand and the rest into your graveyard. You gain life equal to
// the greatest power among creature cards put into your graveyard this way."
// ---------------------------------------------------------------------------

const DISCERNING_TASTE: &str = "Look at the top four cards of your library. Put one of them into your hand and the rest into your graveyard. You gain life equal to the greatest power among creature cards put into your graveyard this way.";

/// O topo do grimório de P0 é Grande (5/5), Pequena (2/2), Terreno e Carta;
/// P0 guarda `kept` na mão. Devolve (vida de P0, cartas no cemitério de P0
/// fora a própria mágica).
fn discerning_taste(keep_big: bool) -> (i32, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_card_to_library_top(P0, "Fundo 0");
    s.add_card_to_library_top(P0, "Fundo 1");
    s.add_card_to_library_top(P0, "Carta");
    s.add_card_to_library_top(P0, "Terreno");
    let small = s.add_creature_to_library_top(P0, "Pequena", 2, 2).id();
    let big = s.add_creature_to_library_top(P0, "Grande", 5, 5).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Discerning Taste", false, DISCERNING_TASTE)
        .with_mana_cost(ManaCost::generic(1))
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = s.build();
    runner.cast(spell).commit();
    let kept = if keep_big { big } else { small };
    let mut offered = false;
    for _ in 0..40 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::DigChoice { .. } => {
                offered = true;
                GameAction::SelectCards { cards: vec![kept] }
            }
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("responde");
    }
    assert!(offered, "a escolha entre as quatro cartas foi oferecida");
    let st = runner.state();
    assert!(
        st.players[0].hand.contains(&kept),
        "a carta guardada foi para a mão"
    );
    let graveyard = st.players[0]
        .graveyard
        .iter()
        .filter(|id| st.objects[*id].name != "Discerning Taste")
        .count();
    (life(&runner, P0), graveyard)
}

/// CR 701.20e + CR 608.2c: guardar a Pequena manda a Grande (5) ao cemitério
/// junto com duas não criaturas; P0 ganha 5.
#[test]
fn discerning_taste_gains_the_greatest_power_milled_into_the_graveyard() {
    assert_eq!(discerning_taste(false), (25, 3));
}

/// Controle: guardar a Grande deixa só a Pequena (2) entre as criaturas que
/// foram para o cemitério; a carta da mão não conta.
#[test]
fn discerning_taste_ignores_the_card_kept_in_hand() {
    assert_eq!(discerning_taste(true), (22, 3));
}

// ---------------------------------------------------------------------------
// Grothama, All-Devouring — "When Grothama leaves the battlefield, each player
// draws cards equal to the amount of damage dealt to Grothama this turn by
// sources they controlled."
// ---------------------------------------------------------------------------

const GROTHAMA: &str = "When Grothama leaves the battlefield, each player draws cards equal to the amount of damage dealt to Grothama this turn by sources they controlled.";

/// Grothama (10/8) é de P0. Quando `damaged`, a Ogra (4/4) de P1 luta com
/// Grothama e uma mágica de P0 causa 2 de dano a Grothama; então P0 exila
/// Grothama. Devolve as cartas compradas por (P0, P1).
fn grothama(damaged: bool) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let grothama = s
        .add_creature_from_oracle(P0, "Grothama, All-Devouring", 10, 8, GROTHAMA)
        .id();
    let ogre = s.add_vanilla(P1, 4, 4);
    for i in 0..8 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let fight = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Luta",
            true,
            "Target creature you control fights target creature you don't control.",
        )
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let shock = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Choque",
            true,
            "Choque deals 2 damage to target creature.",
        )
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let exile = s
        .add_spell_to_hand_from_oracle(P0, "Exílio", true, "Exile target creature.")
        .with_mana_cost(ManaCost::generic(1))
        .id();
    s.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = s.build();
    let hand0 = hand_size(&runner, P0);
    let hand1 = hand_size(&runner, P1);
    let mut cast = 0;
    if damaged {
        runner
            .cast(fight)
            .target_object(grothama)
            .target_object(ogre)
            .resolve();
        runner.cast(shock).target_object(grothama).resolve();
        cast += 2;
    }
    runner.cast(exile).target_object(grothama).resolve();
    cast += 1;
    assert!(
        !runner.state().battlefield.contains(&grothama),
        "Grothama deixou o campo"
    );
    (
        hand_size(&runner, P0) + cast - hand0,
        hand_size(&runner, P1) - hand1,
    )
}

/// CR 120.1 + CR 608.2h: cada jogador compra o dano que fontes sob o controle
/// dele causaram a Grothama neste turno: P0 o Choque (2), P1 a Ogra (4).
#[test]
fn grothama_each_player_draws_the_damage_their_sources_dealt() {
    assert_eq!(grothama(true), (2, 4));
}

/// Controle: sem dano a Grothama neste turno, ninguém compra.
#[test]
fn grothama_draws_nothing_without_damage() {
    assert_eq!(grothama(false), (0, 0));
}

// ---------------------------------------------------------------------------
// Mythweaver Poq — "Whenever one or more nontoken lands you control enter, for
// each of them, conjure a duplicate of it onto the battlefield. This ability
// triggers only once each turn."
// ---------------------------------------------------------------------------

const MYTHWEAVER_POQ: &str = "Whenever one or more nontoken lands you control enter, for each of them, conjure a duplicate of it onto the battlefield. This ability triggers only once each turn.";

/// P0 controla Poq; uma feitiçaria devolve dois terrenos do cemitério ao campo
/// (um lote) e, se `play_after`, P0 ainda joga um terceiro terreno da mão no
/// mesmo turno. Devolve quantos objetos chamados "Ermo A", "Ermo B" e
/// "Ermo C" P0 tem no campo.
fn mythweaver_poq(play_after: bool) -> (usize, usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Mythweaver Poq", 3, 3, MYTHWEAVER_POQ);
    s.add_land_to_graveyard(P0, "Ermo A");
    s.add_land_to_graveyard(P0, "Ermo B");
    let third = s.add_land_to_hand(P0, "Ermo C").id();
    let spell = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Retorno",
            false,
            "Return all land cards from your graveyard to the battlefield.",
        )
        .with_mana_cost(ManaCost::generic(1))
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = s.build();
    runner.cast(spell).resolve();
    runner.advance_until_stack_empty();
    if play_after {
        let card_id = runner.state().objects[&third].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: third,
                card_id,
            })
            .expect("joga o terreno");
        runner.advance_until_stack_empty();
    }
    let st = runner.state();
    let count = |name: &str| {
        st.battlefield
            .iter()
            .filter(|id| {
                let o = &st.objects[*id];
                o.name == name && o.controller == P0
            })
            .count()
    };
    (count("Ermo A"), count("Ermo B"), count("Ermo C"))
}

/// CR 603.2c + CR 707.2: os dois terrenos do lote ganham uma duplicata cada.
#[test]
fn mythweaver_poq_duplicates_each_land_of_the_batch() {
    assert_eq!(mythweaver_poq(false), (2, 2, 0));
}

/// Controle: o terreno jogado depois, no mesmo turno, não é duplicado
/// ("triggers only once each turn"), e as duplicatas conjuradas não disparam
/// de novo.
#[test]
fn mythweaver_poq_triggers_only_once_each_turn() {
    assert_eq!(mythweaver_poq(true), (2, 2, 1));
}

// ---------------------------------------------------------------------------
// Fortune, Loyal Steed — "Whenever Fortune attacks while saddled, at end of
// combat, exile it and up to one creature that saddled it this turn, then
// return those cards to the battlefield under their owner's control."
// ---------------------------------------------------------------------------

const FORTUNE_LOYAL_STEED_CEL: &str = "Whenever Fortune attacks while saddled, at end of combat, exile it and up to one creature that saddled it this turn, then return those cards to the battlefield under their owner's control.\nSaddle 1";

/// P0 sela Fortune com "Montador" e ataca; no fim do combate escolhe o
/// montador (`pick_rider`) ou nenhum. Devolve, para Fortune e o montador,
/// (zona do objeto com esse nome no campo de P0, se houver; quantos estão no
/// exílio).
fn fortune_loyal_steed(pick_rider: bool) -> (bool, bool, usize) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let fortune = s
        .add_creature_from_oracle(P0, "Fortune, Loyal Steed", 2, 4, FORTUNE_LOYAL_STEED_CEL)
        .with_subtypes(vec!["Beast", "Mount"])
        .id();
    let rider = s.add_creature(P0, "Montador", 1, 1).id();
    let mut runner = s.build();
    for id in [fortune, rider] {
        let turn = runner.state().turn_number;
        let object = runner.state_mut().objects.get_mut(&id).unwrap();
        object.summoning_sick = false;
        object.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner
        .act(GameAction::SaddleMount {
            mount_id: fortune,
            creature_ids: vec![],
        })
        .expect("sela");
    runner
        .act(GameAction::SaddleMount {
            mount_id: fortune,
            creature_ids: vec![rider],
        })
        .expect("paga a sela");
    runner.advance_until_stack_empty();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(fortune, AttackTarget::Player(P1))])
        .expect("ataca");
    let _ = runner.combat_damage();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice { cards, .. } => {
                let pick: Vec<ObjectId> = if pick_rider {
                    cards.into_iter().filter(|id| *id == rider).collect()
                } else {
                    Vec::new()
                };
                runner
                    .act(GameAction::SelectCards { cards: pick })
                    .expect("escolhe");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("aceita");
            }
            WaitingFor::Priority { .. }
                if runner.state().stack.is_empty()
                    && runner.state().phase == Phase::PostCombatMain =>
            {
                break;
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("Fortune: {other:?}"),
        }
    }
    let st = runner.state();
    let on_battlefield = |name: &str| {
        st.battlefield
            .iter()
            .any(|id| st.objects[id].name == name && st.objects[id].controller == P0)
    };
    let exiled = st
        .objects
        .values()
        .filter(|o| o.zone == Zone::Exile)
        .count();
    (
        on_battlefield("Fortune, Loyal Steed"),
        on_battlefield("Montador"),
        exiled,
    )
}

/// CR 603.7a + CR 610.3: Fortune e o montador escolhido saem para o exílio no
/// fim do combate e voltam ao campo; nada fica no exílio.
#[test]
fn fortune_blinks_itself_and_its_rider_at_end_of_combat() {
    assert_eq!(fortune_loyal_steed(true), (true, true, 0));
}

/// Controle: sem montador escolhido, só Fortune pisca, e o montador nunca saiu.
#[test]
fn fortune_blinks_alone_without_a_chosen_rider() {
    assert_eq!(fortune_loyal_steed(false), (true, true, 0));
}

const RED_TERROR_CEL: &str = "Advanced Species — Whenever a red source you control deals damage to one or more permanents and/or players, put a +1/+1 counter on The Red Terror.";

/// The Red Terror's +1/+1 counters after `spell_color` "Brasas" deals 1
/// damage to each creature and each opponent (one source, many recipients),
/// then two red creatures deal combat damage to the opponent (two sources).
/// Returns (counters after the spell, counters after combat).
fn the_red_terror(spell_color: engine::types::mana::ManaColor) -> (u32, u32) {
    use engine::game::combat::AttackTarget;
    use engine::types::mana::ManaColor;
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let terror = s
        .add_creature_from_oracle(P0, "The Red Terror", 4, 3, RED_TERROR_CEL)
        .with_color(vec![ManaColor::Red])
        .id();
    let goblins: Vec<ObjectId> = ["Goblin A", "Goblin B"]
        .into_iter()
        .map(|name| {
            s.add_creature(P0, name, 2, 2)
                .with_color(vec![ManaColor::Red])
                .id()
        })
        .collect();
    s.add_creature(P1, "Urso", 3, 3);
    s.add_creature(P1, "Lobo", 3, 3);
    let spell = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Brasas",
            false,
            "Brasas deals 1 damage to each creature and each opponent.",
        )
        .with_mana_cost(ManaCost::zero())
        .with_color(vec![spell_color])
        .id();
    let mut runner = s.build();
    let counters = |runner: &GameRunner| {
        runner.state().objects[&terror]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    assert!(try_cast(&mut runner, spell), "conjura Brasas");
    resolve_stack(&mut runner);
    let after_spell = counters(&runner);
    for id in &goblins {
        let turn = runner.state().turn_number;
        let object = runner.state_mut().objects.get_mut(id).unwrap();
        object.summoning_sick = false;
        object.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(
            &goblins
                .iter()
                .map(|id| (*id, AttackTarget::Player(P1)))
                .collect::<Vec<_>>(),
        )
        .expect("ataca");
    for _ in 0..10 {
        match runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueio");
                break;
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => break,
        }
    }
    let _ = runner.combat_damage();
    resolve_stack(&mut runner);
    (after_spell, counters(&runner))
}

/// CR 120.4b + CR 603.2c: one red source dealing damage to many permanents and
/// a player is one occurrence; two red attackers are two.
#[test]
fn the_red_terror_counts_each_red_source_once_per_damage_event() {
    assert_eq!(the_red_terror(engine::types::mana::ManaColor::Red), (1, 3));
}

/// Control: a green spell's damage is not a red source's.
#[test]
fn the_red_terror_ignores_a_source_that_is_not_red() {
    assert_eq!(
        the_red_terror(engine::types::mana::ManaColor::Green),
        (0, 2)
    );
}

const MATOC_LAVAMANCER_CEL: &str = "Whenever a source you control deals damage, if at least one permanent or player was dealt exactly 2 of that damage, exile the top card of your library. You may play it until the end of your next turn.";

/// Cards P0 has in exile after a zero-cost sorcery with `effect` resolves
/// under Matoc, Lavamancer, which has `library` cards below it.
fn matoc_exiles_after(effect: &str) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Matoc, Lavamancer", 3, 3, MATOC_LAVAMANCER_CEL);
    s.add_creature(P1, "Urso", 2, 2);
    s.add_creature(P1, "Gigante", 5, 5);
    for index in 0..5 {
        s.add_card_to_library_top(P0, &format!("Grimório {index}"));
    }
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Brasas", false, effect)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura Brasas");
    resolve_stack(&mut runner);
    let st = runner.state();
    st.objects
        .values()
        .filter(|o| o.zone == Zone::Exile && o.owner == P0)
        .count()
}

/// CR 603.4 + CR 120.4b: one source dealing exactly 2 to several recipients
/// triggers once; a share of 3 alongside a share of 2 still meets "at least
/// one".
#[test]
fn matoc_triggers_once_when_a_share_of_the_damage_is_exactly_two() {
    assert_eq!(
        matoc_exiles_after(
            "Brasas deals 2 damage to each creature your opponents control and each opponent."
        ),
        1
    );
}

/// CR 603.4: no recipient was dealt exactly 2, so the trigger never fires.
#[test]
fn matoc_ignores_damage_that_is_never_exactly_two() {
    assert_eq!(
        matoc_exiles_after(
            "Brasas deals 3 damage to each creature your opponents control and each opponent."
        ),
        0
    );
}

const STORYWEAVE_CEL: &str = "Choose one —\n• Put two +1/+1 counters on target creature you control.\n• Put two lore counters on target Saga you control. The next time one or more enchantment creatures you control enter this turn, each enters with two additional +1/+1 counters on it.";

/// Casts `spell` choosing mode `mode` and resolves it, aiming any target at
/// `target`.
fn cast_mode_and_resolve(runner: &mut GameRunner, spell: ObjectId, mode: usize, target: ObjectId) {
    assert!(try_cast(runner, spell), "conjura");
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ModeChoice { .. } => GameAction::SelectModes {
                indices: vec![mode],
            },
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![engine::types::ability::TargetRef::Object(target)],
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("inesperado: {other:?}"),
        };
        runner.act(action).expect("ação aceita");
    }
}

/// +1/+1 counters on each enchantment creature token P0 controls, after
/// Storyweave (mode `mode`) and then `first` and `second` token spells.
fn storyweave(mode: usize, first: &str, second: &str) -> Vec<(String, u32)> {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let saga = s
        .add_enchantment_from_oracle(
            P0,
            "Saga Velha",
            "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI, II, III — You gain 1 life.",
        )
        .with_subtypes(vec!["Saga"])
        .id();
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let storyweave = s
        .add_spell_to_hand_from_oracle(P0, "Storyweave", true, STORYWEAVE_CEL)
        .with_mana_cost(ManaCost::zero())
        .id();
    let spells: Vec<ObjectId> = [first, second]
        .into_iter()
        .enumerate()
        .map(|(index, text)| {
            s.add_spell_to_hand_from_oracle(P0, &format!("Fichas {index}"), false, text)
                .with_mana_cost(ManaCost::zero())
                .id()
        })
        .collect();
    let mut runner = s.build();
    let target = if mode == 1 { saga } else { bear };
    cast_mode_and_resolve(&mut runner, storyweave, mode, target);
    for spell in spells {
        assert!(try_cast(&mut runner, spell), "conjura as fichas");
        resolve_stack(&mut runner);
    }
    let st = runner.state();
    let mut out: Vec<(String, u32)> = st
        .battlefield
        .iter()
        .map(|id| &st.objects[id])
        .filter(|o| o.controller == P0 && o.id != bear && o.id != saga)
        .map(|o| {
            (
                o.name.clone(),
                o.counters
                    .get(&engine::types::counter::CounterType::Plus1Plus1)
                    .copied()
                    .unwrap_or(0),
            )
        })
        .collect();
    out.sort();
    out
}

const TWO_SPIRITS: &str = "Create two 1/1 white Spirit enchantment creature tokens.";
const ONE_GLIMMER: &str = "Create a 1/1 white Glimmer enchantment creature token.";
const ONE_SOLDIER: &str = "Create a 1/1 white Soldier creature token.";

/// CR 614.1c + CR 614.12: both enchantment creatures of the next entry get two
/// +1/+1 counters; the shield is then spent, so a later one gets none.
#[test]
fn storyweave_counters_every_enchantment_creature_of_the_next_entry_only() {
    assert_eq!(
        storyweave(1, TWO_SPIRITS, ONE_GLIMMER),
        vec![
            ("Glimmer".to_string(), 0),
            ("Spirit".to_string(), 2),
            ("Spirit".to_string(), 2),
        ]
    );
}

/// CR 614.12: a creature that is not an enchantment neither gets counters nor
/// spends the shield.
#[test]
fn storyweave_waits_past_a_creature_that_is_not_an_enchantment() {
    assert_eq!(
        storyweave(1, ONE_SOLDIER, ONE_GLIMMER),
        vec![("Glimmer".to_string(), 2), ("Soldier".to_string(), 0),]
    );
}

/// Control: the first mode installs no shield.
#[test]
fn storyweave_first_mode_installs_no_entry_shield() {
    assert_eq!(
        storyweave(0, TWO_SPIRITS, ONE_GLIMMER),
        vec![
            ("Glimmer".to_string(), 0),
            ("Spirit".to_string(), 0),
            ("Spirit".to_string(), 0),
        ]
    );
}

const CAPTAIN_EBERHART_CEL: &str = "Double strike\nSpells cast from among cards you drew this turn cost {1} less to cast.\nSpells cast from among cards your opponents drew this turn cost {1} more to cast.";

/// On `caster`'s turn, under P0's Captain Eberhart, `caster` draws a {2}
/// instant with a free "Draw a card." and then tries to cast `which` (the
/// drawn instant, or an identical one that was already in hand) with `mana`
/// red mana. Returns whether the spell made it onto the stack.
fn eberhart_cast(caster: PlayerId, cast_drawn: bool, mana: usize) -> bool {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Captain Eberhart", 1, 2, CAPTAIN_EBERHART_CEL);
    let drawn = s
        .add_spell_to_library_top(caster, "Faísca", true)
        .with_mana_cost(ManaCost::generic(2))
        .from_oracle_text("You gain 1 life.")
        .id();
    let kept = s
        .add_spell_to_hand_from_oracle(caster, "Faísca Velha", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let draw = s
        .add_spell_to_hand_from_oracle(caster, "Leitura", false, "Draw a card.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        st.active_player = caster;
        st.priority_player = caster;
        st.waiting_for = WaitingFor::Priority { player: caster };
    }
    assert!(try_cast(&mut runner, draw), "conjura Leitura");
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&drawn].zone, Zone::Hand, "comprou");
    give_mana(&mut runner, caster.0 as usize, &vec![ManaType::Red; mana]);
    let spell = if cast_drawn { drawn } else { kept };
    let _ = try_cast(&mut runner, spell);
    runner.state().stack.iter().any(|entry| entry.id == spell)
}

/// CR 601.2f + CR 121.1: a card you drew this turn costs {1} less; one that
/// was already in your hand does not.
#[test]
fn captain_eberhart_discounts_only_spells_from_cards_you_drew() {
    assert!(eberhart_cast(P0, true, 1));
    assert!(!eberhart_cast(P0, false, 1));
    assert!(eberhart_cast(P0, false, 2));
}

/// CR 601.2f + CR 121.1: a card an opponent drew this turn costs {1} more for
/// them; one already in their hand keeps its cost.
#[test]
fn captain_eberhart_taxes_spells_from_cards_opponents_drew() {
    assert!(!eberhart_cast(P1, true, 2));
    assert!(eberhart_cast(P1, true, 3));
    assert!(eberhart_cast(P1, false, 2));
}

const DEBT_OF_LOYALTY_CEL: &str =
    "Regenerate target creature. You gain control of that creature if it regenerates this way.";

/// P0 casts Debt of Loyalty on P1's bear, then (when `destroy`) P0 casts
/// "Destroy target creature." on it. Returns the bear's controller, zone and
/// whether it is tapped.
fn debt_of_loyalty(destroy: bool) -> (PlayerId, Zone, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    let debt = s
        .add_spell_to_hand_from_oracle(P0, "Debt of Loyalty", true, DEBT_OF_LOYALTY_CEL)
        .with_mana_cost(ManaCost::zero())
        .id();
    let kill = s
        .add_spell_to_hand_from_oracle(P0, "Terror", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    cast_mode_and_resolve(&mut runner, debt, 0, bear);
    assert_eq!(runner.state().objects[&bear].controller, P1, "ainda de P1");
    if destroy {
        cast_mode_and_resolve(&mut runner, kill, 0, bear);
    }
    let bear = &runner.state().objects[&bear];
    (bear.controller, bear.zone, bear.tapped)
}

/// CR 701.19a + CR 614.1a: the creature regenerates (stays, tapped) and the
/// caster gains control of it as part of that regeneration.
#[test]
fn debt_of_loyalty_takes_the_creature_it_regenerates() {
    assert_eq!(debt_of_loyalty(true), (P0, Zone::Battlefield, true));
}

/// Control: a shield that never regenerates changes no control.
#[test]
fn debt_of_loyalty_without_a_regeneration_changes_nothing() {
    assert_eq!(debt_of_loyalty(false), (P1, Zone::Battlefield, false));
}

const MATOPI_GOLEM_CEL: &str =
    "{1}: Regenerate this creature. When it regenerates this way, put a -1/-1 counter on it.";

/// P0 activates Matopi Golem's regeneration `shields` times, then casts
/// "Destroy target creature." on it `kills` times. Returns its zone and its
/// -1/-1 counters.
fn matopi_golem(shields: usize, kills: usize) -> (Zone, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let golem = s
        .add_creature_from_oracle(P0, "Matopi Golem", 3, 3, MATOPI_GOLEM_CEL)
        .id();
    let kills: Vec<ObjectId> = (0..kills)
        .map(|index| {
            s.add_spell_to_hand_from_oracle(
                P0,
                &format!("Terror {index}"),
                true,
                "Destroy target creature.",
            )
            .with_mana_cost(ManaCost::zero())
            .id()
        })
        .collect();
    let mut runner = s.build();
    for _ in 0..shields {
        give_mana(&mut runner, 0, &[ManaType::Colorless]);
        runner.activate(golem, 0).resolve();
        resolve_stack(&mut runner);
    }
    assert!(
        runner.state().objects[&golem]
            .counters
            .get(&engine::types::counter::CounterType::Minus1Minus1)
            .is_none(),
        "o escudo sozinho não põe marcador"
    );
    for kill in kills {
        cast_mode_and_resolve(&mut runner, kill, 0, golem);
    }
    let golem = &runner.state().objects[&golem];
    (
        golem.zone,
        golem
            .counters
            .get(&engine::types::counter::CounterType::Minus1Minus1)
            .copied()
            .unwrap_or(0),
    )
}

/// CR 701.19a: each regeneration this way puts one -1/-1 counter on the Golem.
#[test]
fn matopi_golem_gets_a_counter_each_time_it_regenerates() {
    assert_eq!(matopi_golem(2, 2), (Zone::Battlefield, 2));
}

/// Control: without a shield the Golem is destroyed and gets no counter.
#[test]
fn matopi_golem_without_a_shield_just_dies() {
    assert_eq!(matopi_golem(0, 1).0, Zone::Graveyard);
}

/// CR 704.5g + CR 701.19a: lethal damage destroys the Golem as a state-based
/// action; the shield regenerates it and the rider still adds its counter.
#[test]
fn matopi_golem_regenerating_from_lethal_damage_gets_its_counter() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let golem = s
        .add_creature_from_oracle(P0, "Matopi Golem", 3, 3, MATOPI_GOLEM_CEL)
        .id();
    let burn = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Brasas",
            true,
            "Brasas deals 3 damage to target creature.",
        )
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Colorless]);
    runner.activate(golem, 0).resolve();
    resolve_stack(&mut runner);
    cast_mode_and_resolve(&mut runner, burn, 0, golem);
    let golem = &runner.state().objects[&golem];
    assert_eq!(golem.zone, Zone::Battlefield);
    assert_eq!(golem.damage_marked, 0);
    assert_eq!(
        golem
            .counters
            .get(&engine::types::counter::CounterType::Minus1Minus1)
            .copied(),
        Some(1)
    );
}

const SOLDEVI_SENTRY_CEL: &str = "{1}: Choose target opponent. Regenerate this creature. When it regenerates this way, that player may draw a card.";

/// P0 activates Soldevi Sentry choosing P1, then (when `kill`) destroys it;
/// P1 accepts the draw. Returns the Sentry's zone and P1's hand size gain.
fn soldevi_sentry(kill: bool) -> (Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let sentry = s
        .add_creature_from_oracle(P0, "Soldevi Sentry", 1, 1, SOLDEVI_SENTRY_CEL)
        .id();
    s.add_card_to_library_top(P1, "Livro");
    let terror = s
        .add_spell_to_hand_from_oracle(P0, "Terror", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let hand_before = runner.state().players[P1.0 as usize].hand.len();
    give_mana(&mut runner, 0, &[ManaType::Colorless]);
    runner.activate(sentry, 0).target_player(P1).resolve();
    resolve_stack(&mut runner);
    if kill {
        assert!(try_cast(&mut runner, terror), "conjura Terror");
        for _ in 0..60 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                    targets: vec![engine::types::ability::TargetRef::Object(sentry)],
                },
                WaitingFor::OptionalEffectChoice { .. } => {
                    GameAction::DecideOptionalEffect { accept: true }
                }
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => panic!("inesperado: {other:?}"),
            };
            runner.act(action).expect("ação aceita");
        }
    }
    let st = runner.state();
    (
        st.objects[&sentry].zone,
        st.players[P1.0 as usize].hand.len() - hand_before,
    )
}

/// CR 701.19a: when the Sentry regenerates, the chosen opponent may draw.
#[test]
fn soldevi_sentry_lets_the_chosen_opponent_draw_when_it_regenerates() {
    assert_eq!(soldevi_sentry(true), (Zone::Battlefield, 1));
}

/// Control: the activation alone draws nothing.
#[test]
fn soldevi_sentry_shield_alone_draws_nothing() {
    assert_eq!(soldevi_sentry(false), (Zone::Battlefield, 0));
}

const SINDBAD_CEL: &str = "{T}: Draw a card and reveal it. If it isn't a land card, discard it.";

/// Sindbad: "{T}: Draw a card and reveal it. If it isn't a land card, discard
/// it." The revealed card is the one drawn (CR 701.20a + CR 608.2c), not the
/// new top of the library. Returns (zone of the drawn card, zone of the card
/// under it).
fn sindbad(top_is_land: bool) -> (Zone, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let sindbad = s
        .add_creature_from_oracle(P0, "Sindbad", 1, 1, SINDBAD_CEL)
        .id();
    // Library top first: the drawn card, then a card of the other kind.
    let (first, second) = if top_is_land {
        let second = s.add_card_to_library_top(P0, "Livro");
        let first = s.add_land_to_library_top(P0, "Ilha").id();
        (first, second)
    } else {
        let second = s.add_land_to_library_top(P0, "Ilha").id();
        let first = s.add_card_to_library_top(P0, "Livro");
        (first, second)
    };
    let mut runner = s.build();
    runner.activate(sindbad, 0).resolve();
    resolve_stack(&mut runner);
    let st = runner.state();
    (st.objects[&first].zone, st.objects[&second].zone)
}

/// CR 701.20a: a drawn nonland card is revealed and discarded; the land under
/// it stays in the library.
#[test]
fn sindbad_discards_the_drawn_nonland_card() {
    assert_eq!(sindbad(false), (Zone::Graveyard, Zone::Library));
}

/// Control: a drawn land is kept, even with a nonland card under it.
#[test]
fn sindbad_keeps_the_drawn_land() {
    assert_eq!(sindbad(true), (Zone::Hand, Zone::Library));
}

const JACE_MIRROR_MAGE_CEL: &str = "Kicker {2}\nWhen Jace enters, if Jace was kicked, create a token that's a copy of Jace, except it's not legendary and its starting loyalty is 1.\n[+1]: Scry 2.\n[0]: Draw a card and reveal it. Remove a number of loyalty counters equal to that card's mana value from Jace.";

/// Jace, Mirror Mage [0]: "Draw a card and reveal it. Remove a number of
/// loyalty counters equal to that card's mana value from Jace." The drawn card
/// is revealed and its mana value comes off Jace (CR 701.20a + CR 122.1); the
/// card under it does not count. Returns (Jace's loyalty, zone of the drawn
/// card).
fn jace_mirror_mage_zero(drawn_mana_value: u32) -> (u32, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let jace = s
        .add_planeswalker_from_oracle(P0, "Jace, Mirror Mage", "Jace", 5, JACE_MIRROR_MAGE_CEL)
        .id();
    // The card under the drawn one has mana value 4.
    s.add_spell_to_library_top(P0, "Funda", true)
        .with_mana_cost(ManaCost::generic(4));
    let drawn = s
        .add_spell_to_library_top(P0, "Topo", true)
        .with_mana_cost(ManaCost::generic(drawn_mana_value))
        .id();
    let mut runner = s.build();
    let zero = runner.state().objects[&jace]
        .abilities
        .iter()
        .position(|ability| format!("{:?}", ability.effect).contains("Draw"))
        .expect("[0] ability");
    runner.activate(jace, zero).resolve();
    resolve_stack(&mut runner);
    let st = runner.state();
    let loyalty = st.objects[&jace]
        .counters
        .get(&engine::types::counter::CounterType::Loyalty)
        .copied()
        .unwrap_or(0);
    (loyalty, st.objects[&drawn].zone)
}

/// CR 122.1: drawing a 2-drop takes two loyalty off Jace.
#[test]
fn jace_mirror_mage_loses_the_drawn_cards_mana_value() {
    assert_eq!(jace_mirror_mage_zero(2), (3, Zone::Hand));
}

/// Control: a 0-drop takes nothing off, even with a 4-drop under it.
#[test]
fn jace_mirror_mage_drawing_a_zero_drop_keeps_its_loyalty() {
    assert_eq!(jace_mirror_mage_zero(0), (5, Zone::Hand));
}

// ---------------------------------------------------------------------------
// Kaito, Dancing Shadow — Whenever one or more creatures you control deal combat
// damage to a player, you may return one of them to its owner's hand. If you
// do, you may activate loyalty abilities of Kaito twice this turn rather than
// only once.
// ---------------------------------------------------------------------------

const KAITO_DANCING_SHADOW: &str = "Whenever one or more creatures you control deal combat damage to a player, you may return one of them to its owner's hand. If you do, you may activate loyalty abilities of Kaito twice this turn rather than only once.\n[+1]: Up to one target creature can't attack or block until your next turn.\n[0]: Draw a card.\n[\u{2212}2]: Create a 2/2 colorless Drone artifact creature token with deathtouch and \"When this token leaves the battlefield, each opponent loses 2 life and you gain 2 life.\"";

/// P0 controla Kaito (lealdade 3), o Urso e o Lobo; os dois atacam P1 sem
/// bloqueio. No gatilho, P0 devolve o Urso (`accept`) ou recusa. Já na
/// segunda fase principal, P0 tenta o [0] de Kaito três vezes. Devolve (zona
/// do Urso, zona do Lobo, ativações aceitas).
fn kaito_dancing_shadow(accept: bool) -> (Zone, Zone, usize) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["C1", "C2", "C3", "C4"]);
    let kaito = s
        .add_planeswalker_from_oracle(
            P0,
            "Kaito, Dancing Shadow",
            "Kaito",
            3,
            KAITO_DANCING_SHADOW,
        )
        .id();
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let wolf = s.add_creature(P0, "Lobo", 3, 3).id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (bear, AttackTarget::Player(P1)),
            (wolf, AttackTarget::Player(P1)),
        ])
        .expect("Urso e Lobo atacam");
    runner.combat_damage();
    if accept {
        drive_preferring(&mut runner, bear);
    } else {
        drive_answering(&mut runner, false);
    }
    runner.advance_to_phase(Phase::PostCombatMain);
    let zero = ability_indices(&runner, kaito, "Draw a card");
    assert_eq!(zero.len(), 1, "o [0] de Kaito");
    let mut activations = 0;
    for _ in 0..3 {
        if runner
            .act(GameAction::ActivateAbility {
                source_id: kaito,
                ability_index: zero[0],
                payment_mode: Default::default(),
            })
            .is_ok()
        {
            activations += 1;
            resolve_stack(&mut runner);
        }
    }
    let st = runner.state();
    (st.objects[&bear].zone, st.objects[&wolf].zone, activations)
}

/// CR 603.2c + CR 608.2d + CR 606.3: o gatilho em lote devolve só a criatura
/// escolhida entre as que causaram dano; feito isso, Kaito ativa lealdade duas
/// vezes no turno — e não três.
#[test]
fn kaito_returns_one_attacker_and_activates_twice() {
    assert_eq!(
        kaito_dancing_shadow(true),
        (Zone::Hand, Zone::Battlefield, 2)
    );
}

/// Controle: recusando, as duas criaturas ficam e Kaito ativa uma vez só.
#[test]
fn kaito_declined_keeps_both_and_activates_once() {
    assert_eq!(
        kaito_dancing_shadow(false),
        (Zone::Battlefield, Zone::Battlefield, 1)
    );
}

// ---------------------------------------------------------------------------
// Gruesome Discovery — "Target player discards two cards. Morbid — If a
// creature died this turn, instead that player reveals their hand, you choose
// two cards from it, then that player discards those cards."
// ---------------------------------------------------------------------------

const GRUESOME_DISCOVERY: &str = "Target player discards two cards.\nMorbid — If a creature died this turn, instead that player reveals their hand, you choose two cards from it, then that player discards those cards.";

/// P1 tem três cartas na mão. Com `morbid`, uma criatura morre antes (Destroy
/// all creatures). P0 conjura Gruesome Discovery em P1; numa escolha de P0
/// sobre a mão revelada, P0 pega "Alvo A" e "Alvo B". Devolve (zona de Alvo A,
/// zona de Alvo B, zona de Fica, P0 escolheu na mão revelada).
fn gruesome_discovery(morbid: bool) -> (Zone, Zone, Zone, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let alvo_a = s.add_card_to_hand(P1, "Alvo A");
    let alvo_b = s.add_card_to_hand(P1, "Alvo B");
    let fica = s.add_card_to_hand(P1, "Fica");
    s.add_creature(P1, "Vítima", 2, 2);
    let wrath = s
        .add_spell_to_hand(P0, "Ira", false)
        .with_mana_cost(free())
        .from_oracle_text("Destroy all creatures.")
        .id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Gruesome Discovery", false, GRUESOME_DISCOVERY)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if morbid {
        assert!(try_cast(&mut runner, wrath), "conjura a Ira");
        resolve_stack(&mut runner);
    }
    assert!(try_cast(&mut runner, spell), "conjura Gruesome Discovery");
    let mut chose_from_revealed = false;
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::RevealChoice { player, cards, .. } => {
                assert_eq!(player, P0, "quem conjura escolhe na mão revelada");
                assert_eq!(cards.len(), 3, "a mão inteira é elegível");
                chose_from_revealed = true;
                GameAction::SelectCards {
                    cards: vec![alvo_a, alvo_b],
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    (zone(alvo_a), zone(alvo_b), zone(fica), chose_from_revealed)
}

/// CR 608.2d: com mórbido, quem conjura escolhe duas cartas da mão revelada e
/// são essas que vão para o cemitério.
#[test]
fn gruesome_discovery_morbid_discards_the_two_cards_the_caster_chose() {
    assert_eq!(
        gruesome_discovery(true),
        (Zone::Graveyard, Zone::Graveyard, Zone::Hand, true)
    );
}

/// Controle: sem criatura morta, o alvo descarta duas cartas à sua escolha e
/// quem conjura não escolhe nada.
#[test]
fn gruesome_discovery_without_morbid_lets_the_player_discard_two() {
    let (a, b, keep, chose) = gruesome_discovery(false);
    assert!(!chose, "sem mórbido não há escolha na mão revelada");
    let discarded = [a, b, keep]
        .iter()
        .filter(|zone| **zone == Zone::Graveyard)
        .count();
    assert_eq!(discarded, 2, "o alvo descarta duas cartas");
}

// ---------------------------------------------------------------------------
// Wand of Orcus — "Whenever equipped creature attacks or blocks, it and Zombies
// you control gain deathtouch until end of turn. Whenever equipped creature
// deals combat damage to a player, create that many 2/2 black Zombie creature
// tokens."
// ---------------------------------------------------------------------------

const WAND_OF_ORCUS: &str = "Whenever equipped creature attacks or blocks, it and Zombies you control gain deathtouch until end of turn.\nWhenever equipped creature deals combat damage to a player, create that many 2/2 black Zombie creature tokens.\nEquip {3}";

/// P0 tem o Urso (3/3, equipado), o Lobo (2/2, sem equipamento) e um Zumbi;
/// P1 tem um Zumbi virado. Ataca o Urso se `equipped_attacks`, senão o Lobo.
/// Devolve (Urso com toque mortífero, Zumbi de P0 com toque mortífero, Zumbi de
/// P1 com toque mortífero, fichas de Zumbi de P0).
fn wand_of_orcus(equipped_attacks: bool) -> (bool, bool, bool, usize) {
    use engine::game::combat::AttackTarget;
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P0, "Urso", 3, 3).id();
    let wolf = s.add_creature(P0, "Lobo", 2, 2).id();
    let my_zombie = s
        .add_creature(P0, "Zumbi Aliado", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let their_zombie = s
        .add_creature(P1, "Zumbi Rival", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let wand = s
        .add_artifact_from_oracle(P0, "Wand of Orcus", WAND_OF_ORCUS)
        .with_subtypes(vec!["Equipment"])
        .as_legendary()
        .id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), wand, bear);
    // O Zumbi de P1 está virado: não bloqueia, o dano vai ao jogador.
    runner
        .state_mut()
        .objects
        .get_mut(&their_zombie)
        .expect("Zumbi Rival")
        .tapped = true;
    runner.advance_to_combat();
    let attacker = if equipped_attacks { bear } else { wolf };
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataca");
    resolve_stack(&mut runner);
    runner.combat_damage();
    resolve_stack(&mut runner);
    let st = runner.state();
    let dt = |id: ObjectId| st.objects[&id].has_keyword(&Keyword::Deathtouch);
    let tokens = st
        .objects
        .values()
        .filter(|o| {
            o.is_token && o.zone == Zone::Battlefield && o.controller == P0 && o.name == "Zombie"
        })
        .count();
    (dt(bear), dt(my_zombie), dt(their_zombie), tokens)
}

/// CR 611.2c: o equipado e os Zumbis de P0 ganham toque mortífero (o Zumbi do
/// oponente não); o dano de 3 cria três fichas de Zumbi.
#[test]
fn wand_of_orcus_grants_deathtouch_and_creates_zombies_for_damage() {
    assert_eq!(wand_of_orcus(true), (true, true, false, 3));
}

/// Controle: quem ataca é outra criatura — nada dispara.
#[test]
fn wand_of_orcus_ignores_an_unequipped_attacker() {
    assert_eq!(wand_of_orcus(false), (false, false, false, 0));
}

// ---------------------------------------------------------------------------
// Jumbo Imp — "At the beginning of your end step, roll a six-sided die and
// remove a number of +1/+1 counters from this creature equal to the result."
// ---------------------------------------------------------------------------

const JUMBO_IMP_END_STEP: &str = "Flying\nAt the beginning of your end step, roll a six-sided die and remove a number of +1/+1 counters from this creature equal to the result.";

/// Jumbo Imp (base 1/1, para sobreviver sem marcadores) com `counters`
/// marcadores +1/+1 chega à etapa final de P0.
/// Devolve (resultado do dado, marcadores depois).
fn jumbo_imp_end_step(counters: u32) -> (u8, u32) {
    use engine::types::counter::CounterType;
    use engine::types::events::GameEvent;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    let imp = s
        .add_creature_from_oracle(P0, "Jumbo Imp", 1, 1, JUMBO_IMP_END_STEP)
        .id();
    s.with_counter(imp, CounterType::Plus1Plus1, counters);
    let mut runner = s.build();
    let mut events = runner.advance_to_phase_collecting_events(Phase::End);
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                events.extend(runner.act(GameAction::PassPriority).expect("passa").events);
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    let rolled = events
        .iter()
        .find_map(|event| match event {
            GameEvent::DieRolled {
                result: Some(r), ..
            } => Some(*r),
            _ => None,
        })
        .expect("o dado foi rolado");
    let left = runner.state().objects[&imp]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (rolled, left)
}

/// CR 706.2: o resultado do dado é quantos marcadores +1/+1 saem.
#[test]
fn jumbo_imp_end_step_removes_counters_equal_to_the_roll() {
    let (rolled, left) = jumbo_imp_end_step(10);
    assert!((1..=6).contains(&rolled));
    assert_eq!(left, 10 - u32::from(rolled));
}

/// Controle: com dois marcadores, um resultado maior tira só os dois.
#[test]
fn jumbo_imp_end_step_removes_at_most_what_it_has() {
    let (rolled, left) = jumbo_imp_end_step(2);
    assert_eq!(left, 2u32.saturating_sub(u32::from(rolled)));
}

// ---------------------------------------------------------------------------
// Altar of the Pantheon — "Your devotion to each color and each combination of
// colors is increased by one."
// ---------------------------------------------------------------------------

const ALTAR_OF_THE_PANTHEON: &str = "Your devotion to each color and each combination of colors is increased by one.\n{T}: Add one mana of any color. If you control a God, a Demigod, or a legendary enchantment, you gain 1 life.";

const EREBOS_GOD_OF_THE_DEAD: &str = "Indestructible\nAs long as your devotion to black is less than five, Erebos isn't a creature.\nYou can't gain life.\n{1}{B}, Pay 2 life: Draw a card.";

/// Erebos ({3}{B}) e mais três símbolos {B} de P0: devoção a preto 4, uma a
/// menos do que Erebos precisa. `altar` diz quem controla o Altar of the
/// Pantheon, se alguém. Devolve se Erebos é criatura.
fn erebos_with_altar(altar: Option<PlayerId>) -> bool {
    use engine::types::card_type::CoreType;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let erebos = {
        let mut card =
            s.add_creature_from_oracle(P0, "Erebos, God of the Dead", 5, 7, EREBOS_GOD_OF_THE_DEAD);
        card.as_enchantment()
            .as_creature()
            .as_legendary()
            .with_subtypes(vec!["God"])
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Black],
                generic: 3,
            });
        card.id()
    };
    s.add_creature(P0, "Cavaleiro Negro", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 0,
        });
    s.add_creature(P0, "Escudeiro Negro", 1, 1)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 1,
        });
    if let Some(controller) = altar {
        s.add_artifact_from_oracle(controller, "Altar of the Pantheon", ALTAR_OF_THE_PANTHEON)
            .with_mana_cost(ManaCost::generic(3));
    }
    let mut runner = s.build();
    engine::game::layers::flush_layers(runner.state_mut());
    runner.state().objects[&erebos]
        .card_types
        .core_types
        .contains(&CoreType::Creature)
}

/// CR 700.5 + CR 700.5a: com o Altar, a devoção a preto de P0 chega a 5 e
/// Erebos vira criatura.
#[test]
fn altar_of_the_pantheon_increases_devotion_by_one() {
    assert!(erebos_with_altar(Some(P0)));
}

/// Controle: sem o Altar, devoção 4 — Erebos não é criatura.
#[test]
fn erebos_without_altar_is_not_a_creature() {
    assert!(!erebos_with_altar(None));
}

/// Controle: o Altar do oponente aumenta só a devoção dele.
#[test]
fn an_opponents_altar_does_not_increase_your_devotion() {
    assert!(!erebos_with_altar(Some(P1)));
}

// ---------------------------------------------------------------------------
// Vastwood Hydra — "When this creature dies, you may distribute a number of
// +1/+1 counters equal to the number of +1/+1 counters on this creature among
// any number of creatures you control."
// ---------------------------------------------------------------------------

const VASTWOOD_HYDRA: &str = "This creature enters with X +1/+1 counters on it.\nWhen this creature dies, you may distribute a number of +1/+1 counters equal to the number of +1/+1 counters on this creature among any number of creatures you control.";

/// Vastwood Hydra (0/0) com `counters` marcadores +1/+1 morre por dano letal.
/// `accept` responde ao "you may". Devolve o total de marcadores +1/+1 nas
/// duas criaturas que P0 ainda controla.
fn vastwood_hydra_dies(counters: u32, accept: bool) -> u32 {
    use engine::types::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let hydra = s
        .add_creature_from_oracle(P0, "Vastwood Hydra", 0, 0, VASTWOOD_HYDRA)
        .with_subtypes(vec!["Hydra"])
        .id();
    s.with_counter(hydra, CounterType::Plus1Plus1, counters);
    let a = s.add_creature(P0, "Bear A", 2, 2).id();
    let b = s.add_creature(P0, "Bear B", 2, 2).id();
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&hydra)
        .expect("Hydra")
        .damage_marked = 99;
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
    engine::game::triggers::process_triggers(runner.state_mut(), &events);
    assert_eq!(runner.state().objects[&hydra].zone, Zone::Graveyard);
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        if runner.act(action).is_err() {
            break;
        }
    }
    let st = runner.state();
    [a, b]
        .iter()
        .map(|id| {
            st.objects[id]
                .counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0)
        })
        .sum()
}

/// CR 601.2d + CR 608.2h: o número vem dos marcadores que a Hydra tinha ao
/// morrer, e todos eles são distribuídos entre as criaturas de P0.
#[test]
fn vastwood_hydra_distributes_as_many_counters_as_it_had() {
    assert_eq!(vastwood_hydra_dies(3, true), 3);
    assert_eq!(vastwood_hydra_dies(5, true), 5);
}

/// Controle: recusando o "you may", nenhum marcador é distribuído.
#[test]
fn vastwood_hydra_declined_distributes_nothing() {
    assert_eq!(vastwood_hydra_dies(3, false), 0);
}

// ---------------------------------------------------------------------------
// Hazezon Tamar
// ---------------------------------------------------------------------------

const HAZEZON_TAMAR: &str = "When Hazezon enters, create X 1/1 Sand Warrior creature tokens that are red, green, and white at the beginning of your next upkeep, where X is the number of lands you control at that time.\nWhen Hazezon leaves the battlefield, exile all Sand Warriors.";

fn sand_warrior_tokens(runner: &GameRunner) -> Vec<ObjectId> {
    runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| runner.state().objects[id].name == "Sand Warrior")
        .collect()
}

/// P0 conjura Hazezon Tamar com duas Florestas em campo e, se `extra_land`,
/// baixa uma terceira depois da entrada. Devolve quantas fichas há na
/// manutenção de P1 e depois da manutenção seguinte de P0, além do runner.
fn hazezon_tamar(extra_land: bool) -> (usize, usize, GameRunner) {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for i in 0..4 {
        s.add_card_to_library_top(P0, &format!("Fundo P0 {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    s.add_basic_land(P0, ManaColor::Green);
    s.add_basic_land(P0, ManaColor::Green);
    s.add_creature(P0, "Guerreiro", 2, 2)
        .with_subtypes(vec!["Human", "Warrior"]);
    let land = s.add_land_to_hand(P0, "Planície extra").id();
    let hazezon = s
        .add_creature_to_hand_from_oracle(P0, "Hazezon Tamar", 2, 4, HAZEZON_TAMAR)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, hazezon), "conjura");
    resolve_stack(&mut runner);
    assert!(sand_warrior_tokens(&runner).is_empty(), "nada na entrada");
    if extra_land {
        let card_id = runner.state().objects[&land].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: land,
                card_id,
            })
            .expect("baixa o terreno");
    }
    pass_until_upkeep_settles(&mut runner, P1);
    let at_opponent_upkeep = sand_warrior_tokens(&runner).len();
    to_next_own_upkeep(&mut runner);
    resolve_stack(&mut runner);
    let at_own_upkeep = sand_warrior_tokens(&runner).len();
    (at_opponent_upkeep, at_own_upkeep, runner)
}

/// CR 603.7a + CR 107.3c: as fichas chegam na próxima manutenção do
/// controlador, com X contado nesse momento (o terreno baixado depois da
/// entrada conta), e são 1/1 vermelhas, verdes e brancas (CR 105.2).
#[test]
fn hazezon_tamar_creates_sand_warriors_counting_lands_at_that_upkeep() {
    use engine::types::mana::ManaColor;
    let (at_opponent_upkeep, at_own_upkeep, runner) = hazezon_tamar(true);
    assert_eq!(at_opponent_upkeep, 0, "não é a manutenção do oponente");
    assert_eq!(at_own_upkeep, 3, "três terrenos na manutenção");
    for id in sand_warrior_tokens(&runner) {
        let token = &runner.state().objects[&id];
        assert_eq!((token.power, token.toughness), (Some(1), Some(1)));
        for color in [ManaColor::Red, ManaColor::Green, ManaColor::White] {
            assert!(token.color.contains(&color), "{color:?} na ficha");
        }
    }
}

/// Controle: sem o terreno extra, X é dois.
#[test]
fn hazezon_tamar_without_the_extra_land_creates_two() {
    let (_, at_own_upkeep, _) = hazezon_tamar(false);
    assert_eq!(at_own_upkeep, 2);
}

/// Quando Hazezon sai do campo, os Sand Warriors são exilados; o Guerreiro
/// (Warrior, mas não Sand) fica.
#[test]
fn hazezon_tamar_leaving_exiles_all_sand_warriors() {
    let (_, _, mut runner) = hazezon_tamar(false);
    let tokens = sand_warrior_tokens(&runner);
    assert_eq!(tokens.len(), 2);
    let hazezon = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Hazezon Tamar")
        .expect("Hazezon em campo");
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), hazezon, Zone::Graveyard, &mut events);
    engine::game::triggers::process_triggers(runner.state_mut(), &events);
    resolve_stack(&mut runner);
    assert!(sand_warrior_tokens(&runner).is_empty(), "fichas exiladas");
    let warrior_stays = runner
        .state()
        .battlefield
        .iter()
        .any(|id| runner.state().objects[id].name == "Guerreiro");
    assert!(warrior_stays, "o Guerreiro fica");
    assert!(
        tokens
            .iter()
            .all(|id| !runner.state().objects.contains_key(id)
                || runner.state().objects[id].zone == Zone::Exile),
        "as fichas foram para o exílio"
    );
}

// ---------------------------------------------------------------------------
// Rescue from the Underworld
// ---------------------------------------------------------------------------

const RESCUE_FROM_THE_UNDERWORLD: &str = "As an additional cost to cast this spell, sacrifice a creature.\nChoose target creature card in your graveyard. Return that card and the sacrificed card to the battlefield under your control at the beginning of your next upkeep. Exile Rescue from the Underworld.";

/// P0 conjura Rescue from the Underworld sacrificando a única criatura que
/// controla e escolhendo a criatura do seu cemitério.
/// Devolve (zona e controlador da escolhida, zona e controlador da
/// sacrificada) na manutenção de P1 e depois na manutenção seguinte de P0, e
/// a zona final da mágica.
#[allow(clippy::type_complexity)]
fn rescue_from_the_underworld() -> ([(Zone, PlayerId); 2], [(Zone, PlayerId); 2], Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for i in 0..4 {
        s.add_card_to_library_top(P0, &format!("Fundo P0 {i}"));
        s.add_card_to_library_top(P1, &format!("Fundo P1 {i}"));
    }
    let rescue = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Rescue from the Underworld",
            true,
            RESCUE_FROM_THE_UNDERWORLD,
        )
        .with_mana_cost(free())
        .id();
    let chosen = s.add_creature_to_graveyard(P0, "Defunto", 3, 3).id();
    let victim = s.add_creature(P0, "Vítima", 2, 2).id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, rescue), "conjura");
    resolve_stack(&mut runner);
    let place = |runner: &GameRunner| {
        [chosen, victim].map(|id| {
            let obj = &runner.state().objects[&id];
            (obj.zone, obj.controller)
        })
    };
    pass_until_upkeep_settles(&mut runner, P1);
    let at_opponent_upkeep = place(&runner);
    to_next_own_upkeep(&mut runner);
    resolve_stack(&mut runner);
    let at_own_upkeep = place(&runner);
    (
        at_opponent_upkeep,
        at_own_upkeep,
        runner.state().objects[&rescue].zone,
    )
}

/// CR 601.2h + CR 603.7a: a criatura escolhida e a sacrificada voltam juntas
/// na próxima manutenção de quem conjurou; a mágica vai para o exílio.
#[test]
fn rescue_from_the_underworld_returns_both_cards_at_the_next_upkeep() {
    let (before, after, rescue_zone) = rescue_from_the_underworld();
    assert_eq!(
        before,
        [(Zone::Graveyard, P0), (Zone::Graveyard, P0)],
        "nada volta na manutenção do oponente"
    );
    assert_eq!(after, [(Zone::Battlefield, P0), (Zone::Battlefield, P0)]);
    assert_eq!(rescue_zone, Zone::Exile);
}

const HUNTED_BY_THE_FAMILY: &str = "Choose up to four target creatures you don't control. For each of them, that creature's controller faces a villainous choice — That creature becomes a 1/1 white Human creature and loses all abilities, or you create a token that's a copy of it.";

/// P0 conjura Hunted by The Family mirando as duas criaturas de P1. P1
/// responde a cada escolha vilanesca com o ramo de `branches`, na ordem em que
/// é perguntado. Devolve quantas perguntas houve, (força, resistência) de cada
/// criatura de P1 e quantas fichas P0 criou.
fn hunted_by_the_family(branches: &[usize]) -> (usize, [(i32, i32); 2], usize) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let hunted = s
        .add_spell_to_hand_from_oracle(P0, "Hunted by The Family", false, HUNTED_BY_THE_FAMILY)
        .with_mana_cost(free())
        .id();
    let first = s.add_creature(P1, "Urso", 4, 4).id();
    let second = s.add_creature(P1, "Lobo", 5, 5).id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, hunted), "conjura");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(first), TargetRef::Object(second)],
            })
            .expect("escolhe as duas criaturas");
    }
    let mut asked = 0;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::ChooseOneOfBranch { player, .. } => {
                assert_eq!(player, P1, "quem escolhe é o controlador da criatura");
                let index = branches.get(asked).copied().unwrap_or(0);
                asked += 1;
                runner
                    .act(GameAction::ChooseBranch { index })
                    .expect("escolhe o ramo");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let st = runner.state();
    let pt = [first, second].map(|id| {
        let obj = &st.objects[&id];
        (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0))
    });
    let tokens = st
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &st.objects[id];
            obj.is_token && obj.controller == P0
        })
        .count();
    (asked, pt, tokens)
}

/// CR 701.55a + CR 608.2c: "For each of them" faz uma escolha vilanesca por
/// criatura alvo; cada resposta vale só para a sua criatura.
#[test]
fn hunted_by_the_family_asks_one_villainous_choice_per_target() {
    let (asked, pt, tokens) = hunted_by_the_family(&[0, 1]);
    assert_eq!(asked, 2, "uma escolha para cada alvo");
    assert_eq!(pt[0], (1, 1), "a primeira virou 1/1");
    assert_eq!(pt[1], (5, 5), "a segunda ficou como era");
    assert_eq!(tokens, 1, "P0 copiou só a segunda");
}

/// Controle: escolhendo o mesmo ramo duas vezes, as duas viram 1/1 e ninguém
/// é copiado.
#[test]
fn hunted_by_the_family_same_branch_twice_shrinks_both() {
    let (asked, pt, tokens) = hunted_by_the_family(&[0, 0]);
    assert_eq!(asked, 2);
    assert_eq!(pt, [(1, 1), (1, 1)]);
    assert_eq!(tokens, 0);
}

const VIEWPOINT_SYNCHRONIZATION: &str = "Freerunning {2}{G} (You may cast this spell for its freerunning cost if you dealt combat damage to a player this turn with an Assassin or commander.)\nSearch your library for up to three basic land cards and reveal them. Put two of them onto the battlefield tapped and the other into your hand, then shuffle.";

const CULTIVATE: &str = "Search your library for up to two basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.";

/// P0 conjura `text` com `lands` terrenos básicos no grimório, acha todos e
/// manda para o campo os primeiros que a partição pedir. Devolve, para cada
/// terreno, (zona, virado).
fn search_split(name: &str, text: &str, lands: usize) -> Vec<(Zone, bool)> {
    use engine::types::card_type::Supertype;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, name, false, text)
        .with_mana_cost(free())
        .id();
    s.add_card_to_library_top(P0, "Fundo");
    let found: Vec<ObjectId> = (0..lands)
        .map(|i| s.add_land_to_library_top(P0, &format!("Floresta {i}")).id())
        .collect();
    let mut runner = s.build();
    for id in &found {
        let obj = runner.state_mut().objects.get_mut(id).unwrap();
        obj.card_types.supertypes.push(Supertype::Basic);
        obj.base_card_types = obj.card_types.clone();
    }
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::SearchChoice { .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: found.clone(),
                    })
                    .expect("acha todos os terrenos");
            }
            WaitingFor::SearchPartitionChoice { primary_count, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: found[..primary_count as usize].to_vec(),
                    })
                    .expect("escolhe os do campo");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    found
        .iter()
        .map(|id| {
            let obj = &runner.state().objects[id];
            (obj.zone, obj.tapped)
        })
        .collect()
}

/// CR 701.23a + CR 608.2c: "Put two of them onto the battlefield tapped and
/// the other into your hand" em frase separada da busca divide os achados.
#[test]
fn viewpoint_synchronization_puts_two_lands_tapped_and_one_in_hand() {
    assert_eq!(
        search_split("Viewpoint Synchronization", VIEWPOINT_SYNCHRONIZATION, 3),
        [
            (Zone::Battlefield, true),
            (Zone::Battlefield, true),
            (Zone::Hand, false)
        ]
    );
}

/// Controle: o Cultivate, com a divisão na mesma frase, segue igual.
#[test]
fn cultivate_still_splits_one_tapped_and_one_in_hand() {
    assert_eq!(
        search_split("Cultivate", CULTIVATE, 2),
        [(Zone::Battlefield, true), (Zone::Hand, false)]
    );
}

const SPECTRAL_ADVERSARY: &str = "Flash\nFlying\nWhen this creature enters, you may pay {1}{U} any number of times. When you pay this cost one or more times, put that many +1/+1 counters on this creature, then up to that many other target artifacts, creatures, and/or enchantments phase out.";

/// P0 conjura o Spectral Adversary (custo zerado) com {U}x4 na reserva, paga
/// {1}{U} `times` vezes e escolhe como alvo as criaturas de P1 de `picks`.
/// Devolve (marcadores +1/+1 no Adversary, se o Adversary saiu de fase, se cada
/// uma das três criaturas de P1 saiu de fase).
fn spectral_adversary(times: u32, picks: usize) -> (u32, bool, Vec<bool>) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let foes: Vec<ObjectId> = (0..3)
        .map(|i| s.add_creature(P1, &format!("Alvo {i}"), 2, 2).id())
        .collect();
    let adversary = s
        .add_creature_to_hand_from_oracle(P0, "Spectral Adversary", 2, 1, SPECTRAL_ADVERSARY)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Blue; 4]);
    assert!(try_cast(&mut runner, adversary), "conjura");
    let mut chosen = foes.iter().copied().take(picks);
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: times > 0 }
            }
            WaitingFor::PayAmountChoice { .. } => GameAction::SubmitPayAmount { amount: times },
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: chosen.next().map(engine::types::ability::TargetRef::Object),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("pedido inesperado: {other:?}"),
        };
        runner.act(action).expect("responde");
    }
    let st = runner.state();
    let counters = st.objects[&adversary]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    let phased = |id: &ObjectId| st.objects[id].is_phased_out();
    (
        counters,
        phased(&adversary),
        foes.iter().map(phased).collect(),
    )
}

/// CR 603.12 + CR 702.26b: pago duas vezes, o Adversary ganha dois marcadores e
/// as duas criaturas escolhidas saem de fase; a terceira e o próprio Adversary
/// ficam.
#[test]
fn spectral_adversary_paid_twice_phases_out_two_others() {
    let (counters, self_phased, foes) = spectral_adversary(2, 2);
    assert_eq!(counters, 2);
    assert!(!self_phased, "o Adversary não sai de fase");
    assert_eq!(foes, [true, true, false]);
}

/// Controle: sem pagar, nada acontece.
#[test]
fn spectral_adversary_unpaid_does_nothing() {
    let (counters, self_phased, foes) = spectral_adversary(0, 2);
    assert_eq!(counters, 0);
    assert!(!self_phased);
    assert_eq!(foes, [false, false, false]);
}

const SOUL_OF_EMANCIPATION: &str = "When this creature enters, destroy up to three other target nonland permanents. For each of those permanents, its controller creates a 3/3 white Angel creature token with flying.";

/// P0 conjura o Soul of Emancipation (custo zerado) e mira as criaturas de
/// `picks`: duas de P1 (a segunda com marcador de escudo) e uma de P0. Devolve
/// (zona de cada uma das três, Anjos 3/3 de P0, Anjos 3/3 de P1).
fn soul_of_emancipation(picks: &[usize]) -> ([Zone; 3], usize, usize) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let first = s.add_creature(P1, "Urso", 2, 2).id();
    let shielded = s.add_creature(P1, "Escudado", 2, 2).id();
    let own = s.add_creature(P0, "Meu", 1, 1).id();
    s.with_counter(shielded, CounterType::Shield, 1);
    let soul = s
        .add_creature_to_hand_from_oracle(P0, "Soul of Emancipation", 6, 6, SOUL_OF_EMANCIPATION)
        .with_mana_cost(free())
        .id();
    let candidates = [first, shielded, own];
    let mut runner = s.build();
    assert!(try_cast(&mut runner, soul), "conjura");
    let mut chosen = picks.iter().map(|&i| candidates[i]);
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: chosen.next().map(engine::types::ability::TargetRef::Object),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("pedido inesperado: {other:?}"),
        };
        runner.act(action).expect("responde");
    }
    let st = runner.state();
    let angels = |player: PlayerId| {
        st.battlefield
            .iter()
            .filter(|id| {
                let obj = &st.objects[id];
                obj.is_token
                    && obj.controller == player
                    && obj.name == "Angel"
                    && obj.power == Some(3)
                    && obj.toughness == Some(3)
            })
            .count()
    };
    (
        candidates.map(|id| st.objects[&id].zone),
        angels(P0),
        angels(P1),
    )
}

/// CR 608.2c + CR 111.2: um Anjo para cada alvo, criado pelo controlador
/// daquele alvo — também para o que o escudo salvou (ruling da carta).
#[test]
fn soul_of_emancipation_gives_each_targets_controller_an_angel() {
    let (zones, p0_angels, p1_angels) = soul_of_emancipation(&[0, 1, 2]);
    assert_eq!(zones, [Zone::Graveyard, Zone::Battlefield, Zone::Graveyard]);
    assert_eq!(p1_angels, 2, "um por criatura de P1, destruída ou não");
    assert_eq!(p0_angels, 1, "um pela criatura de P0");
}

/// Controle: com um alvo só, sai um Anjo só.
#[test]
fn soul_of_emancipation_one_target_one_angel() {
    let (zones, p0_angels, p1_angels) = soul_of_emancipation(&[0]);
    assert_eq!(zones[0], Zone::Graveyard);
    assert_eq!(zones[2], Zone::Battlefield);
    assert_eq!((p0_angels, p1_angels), (0, 1));
}

// A linha de Undaunted fica de fora: o construtor do teste não lê palavra-chave
// e o custo já é zerado.
const DIVERGENT_TRANSFORMATIONS: &str = "Exile two target creatures. For each of those creatures, its controller reveals cards from the top of their library until they reveal a creature card, puts that card onto the battlefield, then shuffles the rest into their library.";

/// P0 conjura Divergent Transformations (custo zerado) mirando as criaturas de
/// `picks` entre (P1 "Urso", P1 "Lobo", P0 "Meu"). Cada grimório tem três
/// criaturas intercaladas com cartas que não são criaturas. Devolve quantas
/// criaturas vindas do grimório estão no campo de P0 e de P1, quantas ficaram
/// na mão, e a zona das três criaturas mirráveis.
fn divergent_transformations(picks: [usize; 2]) -> (usize, usize, usize, [Zone; 3]) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let mut from_library = Vec::new();
    for player in [P0, P1] {
        for i in 0..3 {
            s.add_card_to_library_top(player, &format!("Pedra {i}"));
            from_library.push(
                s.add_creature_to_library_top(player, &format!("Fera {i}"), 3, 3)
                    .id(),
            );
        }
    }
    let first = s.add_creature(P1, "Urso", 2, 2).id();
    let second = s.add_creature(P1, "Lobo", 2, 2).id();
    let own = s.add_creature(P0, "Meu", 1, 1).id();
    let spell = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Divergent Transformations",
            false,
            DIVERGENT_TRANSFORMATIONS,
        )
        .with_mana_cost(free())
        .id();
    let candidates = [first, second, own];
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: picks
                    .iter()
                    .map(|&i| TargetRef::Object(candidates[i]))
                    .collect(),
            })
            .expect("escolhe as duas criaturas");
    }
    resolve_stack(&mut runner);
    let st = runner.state();
    let entered = |player: PlayerId| {
        from_library
            .iter()
            .filter(|id| {
                let obj = &st.objects[id];
                obj.zone == Zone::Battlefield && obj.controller == player
            })
            .count()
    };
    let in_hand = from_library
        .iter()
        .filter(|id| st.objects[id].zone == Zone::Hand)
        .count();
    (
        entered(P0),
        entered(P1),
        in_hand,
        candidates.map(|id| st.objects[&id].zone),
    )
}

/// CR 608.2c + CR 701.20a: as duas criaturas de P1 são exiladas e P1 revela até
/// achar uma criatura duas vezes, pondo cada uma no campo (ruling da carta).
#[test]
fn divergent_transformations_replaces_both_creatures_of_one_player() {
    let (p0, p1, in_hand, zones) = divergent_transformations([0, 1]);
    assert_eq!(zones, [Zone::Exile, Zone::Exile, Zone::Battlefield]);
    assert_eq!((p0, p1, in_hand), (0, 2, 0));
}

/// Controle: uma criatura de cada jogador — cada um revela do próprio grimório
/// uma vez.
#[test]
fn divergent_transformations_each_controller_replaces_their_own() {
    let (p0, p1, in_hand, zones) = divergent_transformations([0, 2]);
    assert_eq!(zones, [Zone::Exile, Zone::Battlefield, Zone::Exile]);
    assert_eq!((p0, p1, in_hand), (1, 1, 0));
}

// ---------------------------------------------------------------------------
// Bounding Felidar — "Whenever this creature attacks while saddled, put a +1/+1
// counter on each other creature you control. You gain 1 life for each of
// those creatures."
// ---------------------------------------------------------------------------

const BOUNDING_FELIDAR: &str = "Whenever this creature attacks while saddled, put a +1/+1 counter on each other creature you control. You gain 1 life for each of those creatures.";

/// Felidar (montado se `saddled`) ataca P1. P0 controla `others` outras
/// criaturas e P1 uma. Devolve (vida de P0, marcadores +1/+1 nas criaturas de
/// P0, marcadores na criatura de P1).
fn bounding_felidar(saddled: bool, others: usize) -> (i32, u32, u32) {
    use engine::game::combat::AttackTarget;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2"]);
    s.with_library_top(P1, &["B1", "B2"]);
    let mine: Vec<_> = (0..others)
        .map(|i| s.add_creature(P0, &format!("Aliado {i}"), 1, 1).id())
        .collect();
    let rival = s.add_creature(P1, "Rival", 2, 2).id();
    let felidar = s
        .add_creature_from_oracle(P0, "Bounding Felidar", 3, 5, BOUNDING_FELIDAR)
        .id();
    let mut runner = s.build();
    {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&felidar).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
        obj.is_saddled = saddled;
    }
    let life_before = runner.state().players[P0.0 as usize].life;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(felidar, AttackTarget::Player(P1))])
        .expect("Felidar ataca");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            wf => panic!("pergunta inesperada: {wf:?}"),
        }
    }
    let st = runner.state();
    let plus = |id| {
        st.objects[id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (
        st.players[P0.0 as usize].life - life_before,
        mine.iter().map(plus).sum(),
        plus(&rival),
    )
}

/// CR 608.2c: as duas outras criaturas de P0 ganham um marcador e P0 ganha 1
/// vida por cada uma delas.
#[test]
fn bounding_felidar_gains_one_life_per_creature_given_a_counter() {
    assert_eq!(bounding_felidar(true, 2), (2, 2, 0));
}

/// Controle: com três criaturas a conta acompanha o conjunto (3 vidas); sem
/// montaria o gatilho não dispara.
#[test]
fn bounding_felidar_count_follows_the_set_and_needs_saddle() {
    assert_eq!(bounding_felidar(true, 3), (3, 3, 0));
    assert_eq!(bounding_felidar(false, 2), (0, 0, 0));
}

// ---------------------------------------------------------------------------
// Soulfire Eruption — "Choose any number of target creatures, planeswalkers,
// and/or players. For each of them, exile the top card of your library, then
// Soulfire Eruption deals damage equal to that card's mana value to that
// permanent or player. You may play the exiled cards until the end of your next
// turn."
// ---------------------------------------------------------------------------

const SOULFIRE_ERUPTION: &str = "Choose any number of target creatures, planeswalkers, and/or players. For each of them, exile the top card of your library, then Soulfire Eruption deals damage equal to that card's mana value to that permanent or player. You may play the exiled cards until the end of your next turn.";

/// P0 conjura Soulfire Eruption (custo zerado) mirando `targets` entre
/// (criatura 2/6 de P1, P1). O grimório de P0 tem no topo uma carta de valor de
/// mana 3 e, abaixo, uma de valor 2. Devolve (dano na criatura, vida perdida por
/// P1, zonas das duas cartas do topo, quais delas P0 pode jogar do exílio).
fn soulfire_eruption(targets: &[usize]) -> (u32, i32, [Zone; 2], [bool; 2]) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for i in 0..3 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let second = s
        .add_creature_to_library_top(P0, "Dois", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let first = s
        .add_creature_to_library_top(P0, "Tres", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let giant = s.add_creature(P1, "Gigante", 2, 6).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Soulfire Eruption", false, SOULFIRE_ERUPTION)
        .with_mana_cost(free())
        .id();
    let candidates = [TargetRef::Object(giant), TargetRef::Player(P1)];
    let mut runner = s.build();
    let life_before = runner.state().players[P1.0 as usize].life;
    let chosen: Vec<TargetRef> = targets.iter().map(|&i| candidates[i].clone()).collect();
    assert!(try_cast(&mut runner, spell), "conjura");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets { targets: chosen })
            .expect("escolhe os alvos");
    }
    resolve_stack(&mut runner);
    let st = runner.state();
    (
        st.objects[&giant].damage_marked,
        life_before - st.players[P1.0 as usize].life,
        [st.objects[&first].zone, st.objects[&second].zone],
        [first, second].map(|id| !st.objects[&id].casting_permissions.is_empty()),
    )
}

/// CR 608.2c + CR 120.3: uma criatura e um jogador — cada um recebe dano igual
/// ao valor de mana da carta exilada na sua vez (3 na criatura, 2 no jogador).
#[test]
fn soulfire_eruption_exiles_once_per_target_including_a_player() {
    let (creature, player, zones, playable) = soulfire_eruption(&[0, 1]);
    assert_eq!((creature, player), (3, 2));
    assert_eq!(zones, [Zone::Exile, Zone::Exile]);
    assert_eq!(playable, [true, true], "as duas exiladas podem ser jogadas");
}

/// Controle: só o jogador — uma carta exilada, 3 de dano, a outra fica no
/// grimório.
#[test]
fn soulfire_eruption_one_target_exiles_one_card() {
    let (creature, player, zones, playable) = soulfire_eruption(&[1]);
    assert_eq!((creature, player), (0, 3));
    assert_eq!(zones, [Zone::Exile, Zone::Library]);
    assert_eq!(playable, [true, false]);
}

// ---------------------------------------------------------------------------
// Druid of the Emerald Grove — "When this creature enters, search your library
// for up to two basic land cards and reveal them, then roll a d20.
// 9 or less | Put those cards into your hand, then shuffle.
// 10—19 | Put one of those cards onto the battlefield tapped and the other into
// your hand, then shuffle.
// 20+ | Put those cards onto the battlefield tapped, then shuffle."
// ---------------------------------------------------------------------------

const DRUID_OF_THE_EMERALD_GROVE: &str = "When this creature enters, search your library for up to two basic land cards and reveal them, then roll a d20.\n9 or less | Put those cards into your hand, then shuffle.\n10\u{2014}19 | Put one of those cards onto the battlefield tapped and the other into your hand, then shuffle.\n20+ | Put those cards onto the battlefield tapped, then shuffle.";

/// Com a semente dada, P0 conjura o Druid (custo zerado), acha uma Floresta e
/// uma Ilha básicas e, se precisar escolher entre elas, escolhe a Floresta.
/// Devolve (resultado do d20, onde ficou a Floresta e se está virada, onde
/// ficou a Ilha e se está virada).
fn druid_of_the_emerald_grove(seed: u64) -> (u8, (Zone, bool), (Zone, bool)) {
    use engine::types::card_type::Supertype;
    use engine::types::events::GameEvent;
    let mut s = GameScenario::new_n_player(2, seed);
    s.at_phase(Phase::PreCombatMain);
    for i in 0..3 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let forest = s
        .add_land_to_library_top(P0, "Forest")
        .with_subtypes(vec!["Forest"])
        .id();
    let island = s
        .add_land_to_library_top(P0, "Island")
        .with_subtypes(vec!["Island"])
        .id();
    let druid = s
        .add_creature_to_hand_from_oracle(
            P0,
            "Druid of the Emerald Grove",
            2,
            3,
            DRUID_OF_THE_EMERALD_GROVE,
        )
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    for id in [forest, island] {
        let obj = runner.state_mut().objects.get_mut(&id).unwrap();
        obj.card_types.supertypes.push(Supertype::Basic);
        obj.base_card_types = obj.card_types.clone();
    }
    assert!(try_cast(&mut runner, druid), "conjura");
    let mut rolled = None;
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::SearchChoice { .. } => GameAction::SelectCards {
                cards: vec![forest, island],
            },
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                assert_eq!(cards.len(), 2, "escolhe entre as duas terras achadas");
                GameAction::SelectCards {
                    cards: vec![forest],
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        let result = runner.act(action).expect("ação legal");
        for event in &result.events {
            if let GameEvent::DieRolled {
                sides: 20,
                result: Some(r),
                ..
            } = event
            {
                rolled = Some(*r);
            }
        }
    }
    let st = runner.state();
    let place = |id: ObjectId| (st.objects[&id].zone, st.objects[&id].tapped);
    (rolled.expect("rolou o d20"), place(forest), place(island))
}

/// CR 706.3b + CR 608.2d: em cada faixa do d20 as duas terras achadas vão
/// para onde a linha manda; na faixa 10—19 a escolhida entra virada e a outra
/// vai para a mão.
#[test]
fn druid_of_the_emerald_grove_splits_the_found_lands_by_roll() {
    let mut seen = [false; 3];
    for seed in 0..120 {
        let (roll, forest, island) = druid_of_the_emerald_grove(seed);
        let (band, expected) = match roll {
            0..=9 => (0, ((Zone::Hand, false), (Zone::Hand, false))),
            10..=19 => (1, ((Zone::Battlefield, true), (Zone::Hand, false))),
            _ => (2, ((Zone::Battlefield, true), (Zone::Battlefield, true))),
        };
        assert_eq!((forest, island), expected, "semente {seed}, d20 = {roll}");
        seen[band] = true;
        if seen == [true; 3] {
            break;
        }
    }
    assert!(seen[1], "a faixa 10—19 apareceu em alguma semente");
}

// ---------------------------------------------------------------------------
// Commander Spock: a carta revelada pode ser conjurada de graça se o valor de
// mana dela for no máximo o número de terrenos com nomes diferentes; se ainda
// estiver no topo depois disso, compra-se uma carta.
// ---------------------------------------------------------------------------

const COMMANDER_SPOCK: &str = "Strange new worlds — Whenever Commander Spock enters or attacks, reveal the top card of your library. You may cast that card without paying its mana cost if that spell's mana value is equal to or less than the number of differently named lands you control. If it's a land card, you may put it onto the battlefield tapped. If that card is still on top of your library, draw a card.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpockTop {
    Creature(u32),
    Land,
}

/// P0 controla Forest, Island e outro Forest (dois nomes diferentes) e conjura
/// Spock com `top` no topo do grimório. `accept` responde às perguntas "you
/// may". Devolve (zona da carta do topo, cartas a mais na mão, ofertas).
fn commander_spock(top: SpockTop, accept: bool) -> (Zone, usize, usize) {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_basic_land(P0, ManaColor::Green);
    s.add_basic_land(P0, ManaColor::Blue);
    s.add_basic_land(P0, ManaColor::Green);
    s.add_card_to_library_top(P0, "Fundo");
    let top_card = match top {
        SpockTop::Creature(mv) => s
            .add_creature_to_library_top(P0, "Topo", 2, 2)
            .with_mana_cost(ManaCost::generic(mv))
            .id(),
        SpockTop::Land => s.add_land_to_library_top(P0, "Ermo").id(),
    };
    let spock = s
        .add_creature_to_hand_from_oracle(P0, "Commander Spock", 3, 3, COMMANDER_SPOCK)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spock), "conjura Spock");
    let hand_after_cast = hand_size(&runner, P0);
    let mut offers = 0;
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                offers += 1;
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("responde ao \"you may\"");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    let st = runner.state();
    (
        st.objects[&top_card].zone,
        hand_size(&runner, P0) - hand_after_cast,
        offers,
    )
}

/// CR 601.2e + CR 202.3: valor de mana 2 com dois nomes de terreno: a carta é
/// conjurada de graça, sai do topo e não há compra.
#[test]
fn commander_spock_casts_the_revealed_card_within_the_land_name_count() {
    assert_eq!(
        commander_spock(SpockTop::Creature(2), true),
        (Zone::Battlefield, 0, 1)
    );
}

/// Controle: valor de mana 3 passa do limite. Mesmo aceitando a oferta, a
/// conjuração é recusada pelo teto (CR 601.2e), a carta segue no topo e é
/// comprada (CR 608.2c + CR 400.7).
#[test]
fn commander_spock_over_the_limit_draws_the_card_still_on_top() {
    let (zone, drawn, _offers) = commander_spock(SpockTop::Creature(3), true);
    assert_eq!((zone, drawn), (Zone::Hand, 1));
}

/// Recusando a conjuração, a carta fica no topo e é comprada.
#[test]
fn commander_spock_declined_cast_draws_the_card() {
    assert_eq!(
        commander_spock(SpockTop::Creature(2), false),
        (Zone::Hand, 1, 1)
    );
}

/// Um terreno revelado pode entrar virado; aí não está mais no topo e não há
/// compra.
#[test]
fn commander_spock_puts_a_revealed_land_onto_the_battlefield_without_drawing() {
    assert_eq!(
        commander_spock(SpockTop::Land, true),
        (Zone::Battlefield, 0, 1)
    );
}

// ---------------------------------------------------------------------------
// Arbiter of the Ideal: "That permanent is an enchantment in addition to its
// other types" fala da carta que acabou de entrar, não do próprio Arbiter.
// ---------------------------------------------------------------------------

const ARBITER_OF_THE_IDEAL: &str = "Flying\nInspired — Whenever this creature becomes untapped, reveal the top card of your library. If it's an artifact, creature, or land card, you may put it onto the battlefield with a manifestation counter on it. That permanent is an enchantment in addition to its other types.";

/// O Arbiter começa virado e uma mágica o desvira (Inspired). Com `top_is_creature`,
/// o topo é uma criatura; senão, uma instantânea. Devolve (zona do topo, topo é
/// encantamento, marcadores de manifestação no topo, Arbiter é encantamento).
fn arbiter_of_the_ideal(top_is_creature: bool) -> (Zone, bool, u32, bool) {
    use engine::types::card_type::CoreType;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_card_to_library_top(P0, "Fundo");
    let top = if top_is_creature {
        s.add_creature_to_library_top(P0, "Topo", 2, 2)
            .with_mana_cost(ManaCost::generic(2))
            .id()
    } else {
        s.add_spell_to_library_top(P0, "Topo", true)
            .with_mana_cost(ManaCost::generic(1))
            .id()
    };
    let arbiter = s
        .add_creature_from_oracle(P0, "Arbiter of the Ideal", 4, 4, ARBITER_OF_THE_IDEAL)
        .id();
    let untap = s
        .add_spell_to_hand_from_oracle(P0, "Desvirar", true, "Untap target creature.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner.state_mut().objects.get_mut(&arbiter).unwrap().tapped = true;
    let mut runner = runner.cast(untap).target_object(arbiter).commit();
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("põe no campo");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    let st = runner.state();
    let is_enchantment = |id: ObjectId| {
        st.objects[&id]
            .card_types
            .core_types
            .contains(&CoreType::Enchantment)
    };
    (
        st.objects[&top].zone,
        is_enchantment(top),
        st.objects[&top]
            .counters
            .get(&CounterType::Generic("manifestation".to_string()))
            .copied()
            .unwrap_or(0),
        is_enchantment(arbiter),
    )
}

/// CR 608.2c + CR 400.7: a criatura revelada entra com o marcador de
/// manifestação e vira encantamento além dos outros tipos; o Arbiter não muda.
#[test]
fn arbiter_of_the_ideal_makes_the_entered_card_an_enchantment() {
    assert_eq!(
        arbiter_of_the_ideal(true),
        (Zone::Battlefield, true, 1, false)
    );
}

/// Controle: uma instantânea revelada fica no grimório, e nada vira encantamento.
#[test]
fn arbiter_of_the_ideal_leaves_an_instant_on_top() {
    assert_eq!(
        arbiter_of_the_ideal(false),
        (Zone::Library, false, 0, false)
    );
}

// ---------------------------------------------------------------------------
// Whirlwind Denial: "For each spell and ability your opponents control, counter
// it unless its controller pays {4}."
// ---------------------------------------------------------------------------

const WHIRLWIND_DENIAL: &str =
    "For each spell and ability your opponents control, counter it unless its controller pays {4}.";

/// Puts a bare instant spell controlled by `controller` on the stack.
fn whirlwind_stack_spell(runner: &mut GameRunner, controller: PlayerId, name: &str) -> ObjectId {
    use engine::types::card_type::CoreType;
    use engine::types::game_state::{CastingVariant, StackEntry, StackEntryKind};
    use engine::types::identifiers::CardId;
    let card = CardId(7400 + runner.state().stack.len() as u64);
    let spell = engine::game::zones::create_object(
        runner.state_mut(),
        card,
        controller,
        name.to_string(),
        Zone::Stack,
    );
    if let Some(obj) = runner.state_mut().objects.get_mut(&spell) {
        obj.card_types.core_types = vec![CoreType::Instant];
    }
    runner.state_mut().stack.push_back(StackEntry {
        id: spell,
        source_id: spell,
        controller,
        kind: StackEntryKind::Spell {
            card_id: card,
            ability: None,
            casting_variant: CastingVariant::Normal,
            actual_mana_spent: 0,
        },
    });
    spell
}

/// Puts an activated ability of a P1 creature on the stack.
fn whirlwind_stack_ability(runner: &mut GameRunner, source: ObjectId) -> ObjectId {
    use engine::types::ability::{Effect, ResolvedAbility};
    use engine::types::game_state::{StackEntry, StackEntryKind};
    let id = ObjectId(9_900);
    runner.state_mut().stack.push_back(StackEntry {
        id,
        source_id: source,
        controller: P1,
        kind: StackEntryKind::ActivatedAbility {
            source_id: source,
            ability: Box::new(ResolvedAbility::new(
                Effect::unimplemented("test", "opponent ability"),
                vec![],
                source,
                P1,
            )),
        },
    });
    id
}

/// Casts Whirlwind Denial over an opponent spell, an opponent ability and a
/// spell of its own controller. `pay` answers each unless prompt in order.
/// Returns (prompted players, opponent spell zone, opponent ability still on
/// the stack, own spell still on the stack, P1 untapped lands).
fn whirlwind_denial(pay: &[bool]) -> (Vec<PlayerId>, Zone, bool, bool, usize) {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let denial = scenario
        .add_spell_to_hand_from_oracle(P0, "Whirlwind Denial", true, WHIRLWIND_DENIAL)
        .id();
    for _ in 0..3 {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    let mut p1_lands = Vec::new();
    for _ in 0..4 {
        p1_lands.push(scenario.add_basic_land(P1, ManaColor::Red));
    }
    let source = scenario.add_creature(P1, "Fonte", 1, 1).id();
    let mut runner = scenario.build();
    let own = whirlwind_stack_spell(&mut runner, P0, "Própria");
    let opponent_spell = whirlwind_stack_spell(&mut runner, P1, "Alheia");
    let opponent_ability = whirlwind_stack_ability(&mut runner, source);

    runner.cast(denial).resolve();
    let mut prompted = Vec::new();
    let mut answers = pay.iter();
    while let WaitingFor::UnlessPayment { player, .. } = runner.state().waiting_for.clone() {
        prompted.push(player);
        let pay = *answers.next().expect("one answer per unless prompt");
        runner
            .act(GameAction::PayUnlessCost { pay })
            .expect("unless answer accepted");
    }
    let state = runner.state();
    let on_stack = |id: ObjectId| state.stack.iter().any(|entry| entry.id == id);
    let untapped = p1_lands
        .iter()
        .filter(|land| state.objects.get(land).is_some_and(|obj| !obj.tapped))
        .count();
    (
        prompted,
        state.objects[&opponent_spell].zone,
        on_stack(opponent_ability),
        on_stack(own),
        untapped,
    )
}

/// CR 608.2c + CR 118.12a + CR 701.6a: each opponent spell and ability is
/// countered unless its controller pays {4}; declining both counters both,
/// and the caster's own spell is not part of the population.
#[test]
fn whirlwind_denial_counters_each_opponent_spell_and_ability_when_unpaid() {
    assert_eq!(
        whirlwind_denial(&[false, false]),
        (vec![P1, P1], Zone::Graveyard, false, true, 4)
    );
}

/// Control: paying {4} for one of them spares exactly that one; the other is
/// still countered.
#[test]
fn whirlwind_denial_spares_the_object_whose_controller_pays() {
    let (prompted, spell_zone, ability_on_stack, own_on_stack, untapped) =
        whirlwind_denial(&[true, false]);
    assert_eq!(prompted, vec![P1, P1]);
    assert!(own_on_stack);
    assert_eq!(untapped, 0, "the {{4}} was paid with P1's four lands");
    assert!(
        (spell_zone == Zone::Stack) ^ ability_on_stack,
        "exactly one of the two survives: spell {spell_zone:?}, ability {ability_on_stack}"
    );
}

// ---------------------------------------------------------------------------
// Boxing Ring: "Whenever a creature you control enters, it fights up to one
// target creature you don't control with the same mana value."
// ---------------------------------------------------------------------------

const BOXING_RING: &str = "Whenever a creature you control enters, it fights up to one target creature you don't control with the same mana value.\n{T}: Create a Treasure token. Activate only if you control a creature that fought this turn.";

/// P0 casts a 3/3 of mana value `mv` with Boxing Ring out; P1 controls a 2/2
/// of mana value 2 and a 2/2 of mana value 3. Returns (offered target ids
/// as P1 creature indices, which P1 creatures died).
fn boxing_ring(mv: u32) -> (Vec<usize>, Vec<usize>) {
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_artifact_from_oracle(P0, "Boxing Ring", BOXING_RING);
    for _ in 0..mv {
        s.add_basic_land(P0, ManaColor::Green);
    }
    let fighter = s
        .add_creature_to_hand_from_oracle(P0, "Lutador", 3, 3, "Vigilance")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: mv,
        })
        .id();
    let foes = [
        s.add_creature(P1, "Dois", 2, 2).id(),
        s.add_creature(P1, "Três", 2, 2).id(),
    ];
    let mut runner = s.build();
    for (id, foe_mv) in [(foes[0], 2), (foes[1], 3)] {
        runner.state_mut().objects.get_mut(&id).unwrap().mana_cost = ManaCost::Cost {
            shards: vec![],
            generic: foe_mv,
        };
    }
    let mut offered = Vec::new();
    assert!(try_cast(&mut runner, fighter), "conjura o lutador");
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::TriggerTargetSelection {
                target_slots,
                selection,
                ..
            } => {
                let slot = &target_slots[selection.current_slot];
                offered = foes
                    .iter()
                    .enumerate()
                    .filter(|(_, id)| slot.legal_targets.contains(&TargetRef::Object(**id)))
                    .map(|(i, _)| i)
                    .collect();
                let pick = offered.first().map(|i| TargetRef::Object(foes[*i]));
                runner
                    .act(GameAction::ChooseTarget { target: pick })
                    .expect("alvo aceito");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    let died = foes
        .iter()
        .enumerate()
        .filter(|(_, id)| runner.state().objects[*id].zone == Zone::Graveyard)
        .map(|(i, _)| i)
        .collect();
    (offered, died)
}

/// CR 701.14a + CR 202.3: only the opposing creature with the entering
/// creature's mana value is a legal target, and the fight kills it.
#[test]
fn boxing_ring_fights_only_a_creature_with_the_same_mana_value() {
    assert_eq!(boxing_ring(3), (vec![1], vec![1]));
}

/// Control: with mana value 2 the other creature is the only choice.
#[test]
fn boxing_ring_follows_the_entering_creatures_mana_value() {
    assert_eq!(boxing_ring(2), (vec![0], vec![0]));
}

const ORATOR_OF_OJUTAI: &str = "As an additional cost to cast this spell, you may reveal a Dragon card from your hand.\nWhen this creature enters, if you revealed a Dragon card or controlled a Dragon as you cast this spell, draw a card.";

/// (Dragon in hand, Dragon on the battlefield, reveal it) -> cards drawn by the
/// enters trigger.
fn orator_of_ojutai(dragon_in_hand: bool, dragon_controlled: bool, reveal: bool) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let orator = scenario
        .add_creature_to_hand_from_oracle(P0, "Orator of Ojutai", 0, 4, ORATOR_OF_OJUTAI)
        .with_subtypes(vec!["Bird", "Monk"])
        .id();
    if dragon_controlled {
        scenario
            .add_creature(P0, "Shivan Dragon", 5, 5)
            .with_subtypes(vec!["Dragon"]);
    }
    let hand_dragon = dragon_in_hand.then(|| {
        scenario
            .add_creature_to_hand_from_oracle(P0, "Hand Dragon", 5, 5, "")
            .with_subtypes(vec!["Dragon"])
            .id()
    });
    for _ in 0..3 {
        scenario.add_card_to_library_top(P0, "Library Card");
    }
    let mut runner = scenario.build();
    let cast = runner.cast(orator);
    let _ = match (reveal, hand_dragon) {
        (true, Some(dragon)) => cast.accept_optional().pay_cost_with(&[dragon]).resolve(),
        _ => cast.decline_optional().resolve(),
    };
    resolve_stack(&mut runner);
    assert_eq!(
        runner.state().objects[&orator].zone,
        Zone::Battlefield,
        "Orator resolved onto the battlefield"
    );
    let library = runner.state().players[P0.0 as usize].library.len();
    3 - library
}

/// CR 601.2 + CR 603.4 + CR 400.7d: the enters trigger draws when a Dragon was
/// revealed as the optional additional cost, or a Dragon was controlled as the
/// spell was cast.
#[test]
fn orator_of_ojutai_draws_with_a_revealed_or_controlled_dragon() {
    assert_eq!(orator_of_ojutai(false, true, false), 1, "controlled Dragon");
    assert_eq!(
        orator_of_ojutai(true, false, true),
        1,
        "revealed Dragon card"
    );
}

/// Control: with neither (a Dragon card kept in hand unrevealed) it draws nothing.
#[test]
fn orator_of_ojutai_without_a_dragon_draws_nothing() {
    assert_eq!(orator_of_ojutai(false, false, false), 0);
    assert_eq!(orator_of_ojutai(true, false, false), 0);
}

const SCRIV_THE_OBLIGATOR: &str = "Flying, deathtouch\nWhenever Scriv enters or attacks, create a white Aura enchantment token named Contract attached to target creature an opponent controls. The token has enchant creature and \"Whenever enchanted creature attacks, it gets +2/+0 until end of turn if it's attacking one of your opponents. Otherwise, its controller loses 2 life.\"";

/// Three players. Scriv (P0) enters and puts a Contract on P1's creature, which
/// then attacks either P2 (one of the Contract controller's opponents) or P0.
/// Returns (Contract tokens, attacker power after the trigger, P1 life).
fn scriv_contract(attack_other_opponent: bool) -> (usize, i32, i32) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let scriv = scenario
        .add_creature_to_hand_from_oracle(P0, "Scriv, the Obligator", 1, 3, SCRIV_THE_OBLIGATOR)
        .id();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    let _ = runner.cast(scriv).resolve();
    resolve_stack(&mut runner);
    let contracts: Vec<ObjectId> = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| runner.state().objects[id].name == "Contract")
        .collect();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.advance_to_combat();
    let defender = if attack_other_opponent {
        PlayerId(2)
    } else {
        P0
    };
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(defender))])
        .expect("Bear attacks");
    resolve_stack(&mut runner);
    let power = runner.state().objects[&bear].power.unwrap_or_default();
    (contracts.len(), power, life(&runner, P1))
}

/// CR 506.3 + CR 508.1b + CR 608.2c: attacking one of the Contract controller's
/// opponents gives +2/+0 once, and nobody loses life.
#[test]
fn scriv_contract_pumps_a_creature_attacking_another_opponent() {
    assert_eq!(scriv_contract(true), (1, 4, 20));
}

/// Control: attacking the Contract's controller is the "Otherwise" branch: the
/// enchanted creature's controller loses 2 life, once, and the creature is not
/// pumped.
#[test]
fn scriv_contract_drains_a_creature_attacking_its_controller() {
    assert_eq!(scriv_contract(false), (1, 2, 18));
}

// ---------------------------------------------------------------------------
// Dragonbroods' Relic — "Create a 4/4 Dragon creature token named Reliquary
// Dragon that's all colors. It has flying, lifelink, and "When this token
// enters, it deals 3 damage to any target."" The catalog also mirrors the
// Reliquary Dragon's abilities, so the defining sentence must not add a second
// enters trigger on top of it.
// ---------------------------------------------------------------------------

const DRAGONBROODS_RELIC: &str = "{T}, Tap an untapped creature you control: Add one mana of any color.\n{3}{W}{U}{B}{R}{G}, Sacrifice this artifact: Create a 4/4 Dragon creature token named Reliquary Dragon that's all colors. It has flying, lifelink, and \"When this token enters, it deals 3 damage to any target.\" Activate only as a sorcery.";

/// CR 111.3: the "It has …" sentence is the Reliquary Dragon's text: it has
/// flying and lifelink, and exactly one enters trigger, which resolves once.
#[test]
fn reliquary_dragon_has_its_defined_abilities_once() {
    use engine::types::keywords::KeywordKind;
    use engine::types::triggers::TriggerMode;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let relic = scenario
        .add_artifact_from_oracle(P0, "Dragonbroods' Relic", DRAGONBROODS_RELIC)
        .id();
    let mut runner = scenario.build();
    give_mana(
        &mut runner,
        0,
        &[
            ManaType::White,
            ManaType::Blue,
            ManaType::Black,
            ManaType::Red,
            ManaType::Green,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    let index = runner.state().objects[&relic]
        .abilities
        .iter()
        .position(|ability| ability.effect.is_token_creator())
        .expect("the token-creating ability");
    let _ = runner.activate(relic, index).target_player(P1).resolve();
    resolve_stack(&mut runner);
    // CR 120.3a + CR 702.15b: one enters trigger deals 3 to P1 once, and the
    // Dragon's lifelink gains P0 3 once.
    assert_eq!((life(&runner, P0), life(&runner, P1)), (23, 17));
    let state = runner.state();
    let dragons: Vec<ObjectId> = state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].name == "Reliquary Dragon")
        .collect();
    assert_eq!(dragons.len(), 1, "one Reliquary Dragon");
    let dragon = dragons[0];
    let enters_triggers = state.objects[&dragon]
        .trigger_definitions
        .as_slice()
        .iter()
        .filter(|entry| entry.definition.mode == TriggerMode::ChangesZone)
        .count();
    assert_eq!(enters_triggers, 1, "one enters trigger");
    for kind in [KeywordKind::Flying, KeywordKind::Lifelink] {
        assert!(
            engine::game::keywords::object_has_effective_keyword_kind(state, dragon, kind),
            "{kind:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Smoke Spirits' Aid — "For each of up to X target creatures, create a red
// Aura enchantment token named Smoke Blessing attached to that creature. Those
// tokens have enchant creature and "When enchanted creature dies, it deals 1
// damage to its controller and you create a Treasure token.""
// ---------------------------------------------------------------------------

const SMOKE_SPIRITS_AID: &str = "For each of up to X target creatures, create a red Aura enchantment token named Smoke Blessing attached to that creature. Those tokens have enchant creature and \"When enchanted creature dies, it deals 1 damage to its controller and you create a Treasure token.\"";

/// Casts Smoke Spirits' Aid for X = 2 choosing `chosen` of P1's two creatures,
/// then destroys the first chosen creature. Returns (Smoke Blessing hosts in
/// choice order, P0 life, P1 life, P0 Treasures).
fn smoke_spirits_aid(chosen: usize) -> (Vec<ObjectId>, i32, i32, usize) {
    use engine::game::game_object::AttachTarget;
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaCostShard;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let aid = scenario
        .add_spell_to_hand_from_oracle(P0, "Smoke Spirits' Aid", false, SMOKE_SPIRITS_AID)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let execute = scenario
        .add_spell_to_hand_from_oracle(P0, "Execute", true, "Destroy target creature.")
        .id();
    let foes = [
        scenario.add_creature(P1, "Bear", 2, 2).id(),
        scenario.add_creature(P1, "Wolf", 2, 2).id(),
    ];
    let mut runner = scenario.build();
    give_mana(
        &mut runner,
        0,
        &[ManaType::Red, ManaType::Colorless, ManaType::Colorless],
    );
    assert!(try_cast(&mut runner, aid), "casts Smoke Spirits' Aid");
    let mut picked = 0;
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 2 },
            WaitingFor::TargetSelection { .. } if picked < chosen => {
                picked += 1;
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(foes[picked - 1])),
                }
            }
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget { target: None },
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("a legal action"),
        };
        runner.act(action).expect("action accepted");
    }
    let hosts: Vec<ObjectId> = foes
        .iter()
        .copied()
        .filter(|foe| {
            runner.state().battlefield.iter().any(|id| {
                let obj = &runner.state().objects[id];
                obj.name == "Smoke Blessing" && obj.attached_to == Some(AttachTarget::Object(*foe))
            })
        })
        .collect();
    let blessings = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[*id].name == "Smoke Blessing")
        .count();
    assert_eq!(
        blessings,
        hosts.len(),
        "every Smoke Blessing enchants a target"
    );
    let _ = runner.cast(execute).target_object(foes[0]).resolve();
    resolve_stack(&mut runner);
    let treasures = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &runner.state().objects[*id];
            obj.name == "Treasure" && obj.controller == P0
        })
        .count();
    (hosts, life(&runner, P0), life(&runner, P1), treasures)
}

/// CR 601.2c + CR 608.2c + CR 303.4b: one Smoke Blessing enchants each chosen
/// target. CR 603.10a + CR 120.3a: when an enchanted creature dies, the Aura
/// deals 1 damage to that creature's controller and its controller creates a
/// Treasure, once.
#[test]
fn smoke_spirits_aid_blesses_each_chosen_creature() {
    let (hosts, p0, p1, treasures) = smoke_spirits_aid(2);
    assert_eq!(hosts.len(), 2);
    assert_eq!((p0, p1, treasures), (20, 19, 1));
}

/// Control: choosing fewer targets than X creates a Smoke Blessing only for the
/// chosen creature.
#[test]
fn smoke_spirits_aid_blesses_only_the_chosen_creatures() {
    let (hosts, p0, p1, treasures) = smoke_spirits_aid(1);
    assert_eq!(hosts.len(), 1);
    assert_eq!((p0, p1, treasures), (20, 19, 1));
}

const SEE_THE_UNWRITTEN: &str = "Reveal the top eight cards of your library. You may put a creature card from among them onto the battlefield. Put the rest into your graveyard.\nFerocious — If you control a creature with power 4 or greater, you may put two creature cards onto the battlefield instead of one.";

/// Conjura See the Unwritten com uma criatura de força `power` em campo e
/// duas criaturas entre as oito cartas reveladas, aceitando o máximo que a
/// escolha permite. Devolve (quantas a escolha permite, quantas das reveladas
/// entraram, cartas no cemitério de P0).
fn see_the_unwritten(power: i32) -> (usize, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "See the Unwritten", false, SEE_THE_UNWRITTEN)
        .with_mana_cost(free())
        .id();
    scenario.add_creature(P0, "Guardião", power, 4);
    scenario.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8"]);
    scenario.with_library_top(P1, &["B1", "B2"]);
    let revealed = [
        scenario.add_creature_to_library_top(P0, "Lobo", 2, 2).id(),
        scenario.add_creature_to_library_top(P0, "Urso", 2, 2).id(),
    ];
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "casts See the Unwritten");
    let mut allowed = 0;
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DigChoice {
                keep_count,
                selectable_cards,
                ..
            } => {
                allowed = *keep_count;
                GameAction::SelectCards {
                    cards: selectable_cards.iter().copied().take(*keep_count).collect(),
                }
            }
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("a legal action"),
        };
        runner.act(action).expect("action accepted");
    }
    let entered = revealed
        .iter()
        .filter(|id| runner.state().battlefield.contains(id))
        .count();
    (allowed, entered, runner.state().players[0].graveyard.len())
}

/// CR 614.1a + CR 701.20e: com ferocious, a alternativa "instead of one"
/// escolhe duas criaturas entre as mesmas oito cartas reveladas.
#[test]
fn see_the_unwritten_ferocious_puts_two_creatures() {
    // 8 reveladas, 2 entram; as outras 6 e a própria mágica vão ao cemitério.
    assert_eq!(see_the_unwritten(4), (2, 2, 7));
}

/// Controle: sem criatura de força 4, só uma criatura entra.
#[test]
fn see_the_unwritten_without_ferocious_puts_one_creature() {
    assert_eq!(see_the_unwritten(3), (1, 1, 8));
}

const OPEN_THE_WAY: &str = "X can't be greater than the number of players in the game.\nReveal cards from the top of your library until you reveal X land cards. Put those land cards onto the battlefield tapped and the rest on the bottom of your library in a random order.";

/// Conjura uma mágica {X}{G}{G} com sete manas disponíveis num jogo de dois
/// jogadores e anuncia o maior X que o motor oferece. Devolve (X máximo
/// oferecido, terrenos que entraram virados).
fn open_the_way(oracle: &str) -> (u32, usize) {
    use engine::types::mana::ManaCostShard;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Open the Way", false, oracle)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Green, ManaCostShard::Green],
            generic: 0,
        })
        .id();
    scenario.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5", "A6"]);
    scenario.with_library_top(P1, &["B1", "B2"]);
    for i in 0..6 {
        scenario.add_land_to_library_top(P0, &format!("Terreno {i}"));
    }
    let mut runner = scenario.build();
    give_mana(&mut runner, 0, &[ManaType::Green; 7]);
    assert!(try_cast(&mut runner, spell), "casts Open the Way");
    let mut offered = 0;
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseXValue { max, .. } => {
                offered = *max;
                GameAction::ChooseX { value: *max }
            }
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("a legal action"),
        };
        runner.act(action).expect("action accepted");
    }
    let st = runner.state();
    let entered = st
        .battlefield
        .iter()
        .filter(|id| st.objects[*id].name.starts_with("Terreno") && st.objects[*id].tapped)
        .count();
    (offered, entered)
}

/// CR 107.3a + CR 601.2b: com dois jogadores, X não passa de 2 mesmo com mana
/// para mais; dois terrenos entram virados.
#[test]
fn open_the_way_caps_x_at_the_number_of_players() {
    assert_eq!(open_the_way(OPEN_THE_WAY), (2, 2));
}

/// Controle: sem a linha do teto, o X segue limitado só pela mana (5).
#[test]
fn open_the_way_without_the_cap_line_is_bounded_by_mana() {
    let uncapped = OPEN_THE_WAY.split_once('\n').expect("two lines").1;
    assert_eq!(open_the_way(uncapped), (5, 5));
}

const TWINNING_STAFF: &str = "If you would copy a spell one or more times, instead copy it that many times plus an additional time. You may choose new targets for the additional copy.\n{7}, {T}: Copy target instant or sorcery spell you control. You may choose new targets for the copy.";

/// Copia um Shock (alvo: P1) com uma mágica que mantém os alvos do original.
/// Devolve (cópias criadas, escolhas de novos alvos oferecidas).
fn twinning_staff(with_staff: bool) -> (usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if with_staff {
        scenario.add_artifact_from_oracle(P0, "Twinning Staff", TWINNING_STAFF);
    }
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.")
        .with_mana_cost(free())
        .id();
    let copier = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Eco Fiel",
            true,
            "Copy target instant or sorcery spell.",
        )
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.cast(shock).target_player(P1).commit();
    runner.cast(copier).target_object(shock).commit();
    let mut prompts = 0;
    for _ in 0..6 {
        match runner.state().waiting_for {
            WaitingFor::CopyRetarget { player: P0, .. } => {
                prompts += 1;
                runner
                    .act(GameAction::KeepAllCopyTargets)
                    .expect("keep the copy's targets");
            }
            WaitingFor::Priority { .. } if runner.state().objects[&copier].zone == Zone::Stack => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    let copies = runner
        .state()
        .stack
        .iter()
        .filter(|entry| entry.id != shock)
        .count();
    (copies, prompts)
}

/// CR 707.10 + CR 707.10c: Twinning Staff soma uma cópia; a cópia original
/// mantém o alvo sem perguntar e só a cópia adicional oferece novos alvos.
#[test]
fn twinning_staff_adds_a_copy_that_may_choose_new_targets() {
    assert_eq!(twinning_staff(true), (2, 1));
}

/// Controle: sem o cajado, uma cópia, com os alvos do original e sem pergunta.
#[test]
fn copy_without_twinning_staff_keeps_its_targets_silently() {
    assert_eq!(twinning_staff(false), (1, 0));
}

const WEFTWALKING: &str = "When this enchantment enters, if you cast it, shuffle your hand and graveyard into your library, then draw seven cards.\nThe first spell each player casts during each of their turns may be cast without paying its mana cost.";

/// No turno de P0, sem mana: P0 tenta duas mágicas de custo {2} e P1 tenta um
/// instantâneo de custo {2}. Devolve (1ª de P0 conjurada, 2ª de P0 conjurada,
/// instantâneo de P1 conjurado).
fn weftwalking(oracle: &str) -> (bool, bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Weftwalking", oracle);
    let first = scenario
        .add_spell_to_hand_from_oracle(P0, "Primeira", false, "Draw a card.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let second = scenario
        .add_spell_to_hand_from_oracle(P0, "Segunda", false, "Draw a card.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let response = scenario
        .add_spell_to_hand_from_oracle(P1, "Resposta", true, "Draw a card.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    scenario.with_library_top(P0, &["A1", "A2", "A3"]);
    scenario.with_library_top(P1, &["B1", "B2", "B3"]);
    let mut runner = scenario.build();
    let first_cast = try_cast(&mut runner, first);
    // Resolve a primeira antes de tentar a segunda.
    for _ in 0..4 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    let second_cast = try_cast(&mut runner, second);
    // P1 recebe prioridade no turno de P0 para tentar o instantâneo.
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let response_cast = try_cast(&mut runner, response);
    (first_cast, second_cast, response_cast)
}

/// CR 601.2f + CR 109.5: só a primeira mágica de P0 no próprio turno sai de
/// graça; a segunda pede mana, e P1 não ganha nada no turno de P0.
#[test]
fn weftwalking_frees_only_the_first_spell_of_each_players_own_turn() {
    assert_eq!(weftwalking(WEFTWALKING), (true, false, false));
}

/// Controle: sem a linha da permissão, nenhuma mágica sai sem mana.
#[test]
fn weftwalking_without_the_free_line_needs_mana() {
    let etb_only = WEFTWALKING.split_once('\n').expect("two lines").0;
    assert_eq!(weftwalking(etb_only), (false, false, false));
}

/// Texto oficial de Signal the Clans.
const SIGNAL_THE_CLANS: &str = "Search your library for three creature cards and reveal them. \
If you reveal three cards with different names, choose one of them at random and put that card \
into your hand. Shuffle the rest into your library.";

/// Conjura Signal the Clans com três criaturas de `names` no topo do grimório
/// de P0 e escolhe as três na busca. Devolve quantas das achadas foram para a
/// mão e quantas ficaram no grimório, e se a resolução terminou sem outra
/// pergunta.
fn signal_the_clans(names: [&str; 3]) -> (usize, usize, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let found: Vec<ObjectId> = names
        .iter()
        .map(|name| scenario.add_creature_to_library_top(P0, name, 2, 2).id())
        .collect();
    scenario.with_library_top(P0, &["Topo"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Signal the Clans", true, SIGNAL_THE_CLANS)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    let WaitingFor::SearchChoice { cards, .. } = runner.state().waiting_for.clone() else {
        panic!("esperava a busca, veio {:?}", runner.state().waiting_for);
    };
    for id in &found {
        assert!(cards.contains(id), "a criatura {id:?} deve ser oferecida");
    }
    runner
        .act(GameAction::SelectCards {
            cards: found.clone(),
        })
        .expect("a escolha da busca retoma a mágica");
    for _ in 0..4 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    let zone_of = |id: &ObjectId| runner.state().objects[id].zone;
    let in_hand = found.iter().filter(|id| zone_of(id) == Zone::Hand).count();
    let in_library = found
        .iter()
        .filter(|id| zone_of(id) == Zone::Library)
        .count();
    let settled = runner.state().stack.is_empty()
        && matches!(runner.state().waiting_for, WaitingFor::Priority { .. });
    (in_hand, in_library, settled)
}

/// CR 701.23a + CR 201.2a + CR 608.2d: com três nomes diferentes, uma das
/// três achadas vai ao acaso para a mão e as outras duas voltam embaralhadas
/// ao grimório.
#[test]
fn signal_the_clans_puts_one_random_found_card_into_hand() {
    assert_eq!(signal_the_clans(["Urso", "Lobo", "Corvo"]), (1, 2, true));
}

/// Controle: com dois nomes iguais a condição falha e as três ficam no
/// grimório.
#[test]
fn signal_the_clans_with_a_repeated_name_keeps_all_in_library() {
    assert_eq!(signal_the_clans(["Urso", "Urso", "Corvo"]), (0, 3, true));
}

/// Primeira linha do texto oficial de Gluttonous Hellkite (a segunda é
/// "Flying, trample").
const GLUTTONOUS_HELLKITE: &str = "When you cast this spell, each player sacrifices X creatures. \
This creature enters with two +1/+1 counters on it for each creature sacrificed this way.";

/// Conjura Gluttonous Hellkite com X = 1. P0 controla uma criatura; P1
/// controla uma se `opponent_creature`. Devolve os marcadores +1/+1 do
/// Hellkite no campo e quantas criaturas foram sacrificadas.
fn gluttonous_hellkite(opponent_creature: bool) -> (u32, usize) {
    use engine::types::mana::ManaCostShard;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Lobo", 2, 2).id();
    let theirs = opponent_creature.then(|| scenario.add_creature(P1, "Corvo", 1, 1).id());
    let spell = scenario
        .add_creature_to_hand_from_oracle(P0, "Gluttonous Hellkite", 3, 3, GLUTTONOUS_HELLKITE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    give_mana(&mut runner, 0, &[ManaType::Colorless; 2]);
    assert!(try_cast(&mut runner, spell), "conjura o Hellkite");
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseXValue { max, .. } => GameAction::ChooseX { value: *max },
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let hellkite = st
        .battlefield
        .iter()
        .find(|id| st.objects[*id].name == "Gluttonous Hellkite")
        .expect("o Hellkite entra");
    let counters = st.objects[hellkite]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    let sacrificed = std::iter::once(mine)
        .chain(theirs)
        .filter(|id| st.objects[id].zone == Zone::Graveyard)
        .count();
    (counters, sacrificed)
}

/// CR 603.1 + CR 614.1c + CR 608.2h: o gatilho de conjurar sacrifica uma
/// criatura de cada jogador e a contagem fica fixa nesse momento: o Hellkite
/// entra com dois marcadores por criatura sacrificada (4).
#[test]
fn gluttonous_hellkite_enters_with_two_counters_per_creature_sacrificed() {
    assert_eq!(gluttonous_hellkite(true), (4, 2));
}

/// Controle: sem criatura do oponente só uma é sacrificada, e o Hellkite
/// entra com dois marcadores.
#[test]
fn gluttonous_hellkite_counts_only_the_creatures_actually_sacrificed() {
    assert_eq!(gluttonous_hellkite(false), (2, 1));
}

/// Primeira linha do texto oficial de Naya Soulbeast (a segunda é "Trample").
const NAYA_SOULBEAST: &str = "When you cast this spell, each player reveals the top card of their library. \
This creature enters with X +1/+1 counters on it, where X is the total mana value of all cards revealed this way.";

/// Conjura Naya Soulbeast com o topo do grimório de P0 custando `mine` e o
/// de P1 custando `theirs` (mana genérica). Devolve os marcadores +1/+1 da
/// criatura no campo.
fn naya_soulbeast(mine: u32, theirs: u32) -> u32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for (player, generic, name) in [(P0, mine, "Topo A"), (P1, theirs, "Topo B")] {
        scenario
            .add_creature_to_library_top(player, name, 1, 1)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic,
            });
    }
    let spell = scenario
        .add_creature_to_hand_from_oracle(P0, "Naya Soulbeast", 0, 0, NAYA_SOULBEAST)
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "conjura o Soulbeast");
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let beast = st
        .battlefield
        .iter()
        .find(|id| st.objects[*id].name == "Naya Soulbeast")
        .expect("o Soulbeast entra");
    st.objects[beast]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 603.1 + CR 701.20b + CR 614.1c: cada jogador revela o topo; o
/// Soulbeast entra com marcadores iguais à soma dos valores de mana (3 + 2).
#[test]
fn naya_soulbeast_enters_with_the_total_mana_value_revealed() {
    assert_eq!(naya_soulbeast(3, 2), 5);
}

/// Controle: o topo de P1 sem custo não soma nada; só os 4 de P0 contam.
#[test]
fn naya_soulbeast_counts_each_players_revealed_card() {
    assert_eq!(naya_soulbeast(4, 0), 4);
}

/// Primeira linha do texto oficial de Chronomantic Escape (a segunda é o
/// Suspend 3—{2}{W}).
const CHRONOMANTIC_ESCAPE: &str = "Until your next turn, creatures can't attack you. \
Exile Chronomantic Escape with three time counters on it.";

/// P0 resolve (ou não) Chronomantic Escape no próprio turno. Depois, no
/// turno de P1, diz se a criatura de P1 que já estava no campo e uma que
/// entrou depois podem atacar P0, e quantos marcadores de tempo a carta
/// exilada tem.
fn chronomantic_escape(cast: bool) -> (bool, bool, Option<u32>) {
    chronomantic_escape_with(cast).0
}

fn chronomantic_escape_with(
    cast: bool,
) -> (
    (bool, bool, Option<u32>),
    Vec<engine::types::ability::GameRestriction>,
) {
    use engine::game::combat::{declare_attackers, AttackTarget};
    use engine::types::card_type::CoreType;
    use engine::types::identifiers::CardId;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let early = scenario.add_creature(P1, "Urso", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Chronomantic Escape", false, CHRONOMANTIC_ESCAPE)
        .id();
    let mut runner = scenario.build();
    if cast {
        assert!(try_cast(&mut runner, spell), "conjura Chronomantic Escape");
        for _ in 0..20 {
            let action = match &runner.state().waiting_for {
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                _ => engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("uma ação legal"),
            };
            runner.act(action).expect("ação aceita");
        }
    }
    let state = runner.state_mut();
    // CR 611.2c: uma criatura que entra depois da resolução também é atingida.
    let late = engine::game::zones::create_object(
        state,
        CardId(90_000),
        P1,
        "Lobo".to_string(),
        Zone::Battlefield,
    );
    let obj = state.objects.get_mut(&late).expect("Lobo");
    obj.card_types.core_types.push(CoreType::Creature);
    obj.base_card_types = obj.card_types.clone();
    obj.power = Some(2);
    obj.toughness = Some(2);
    obj.base_power = Some(2);
    obj.base_toughness = Some(2);
    for id in [early, late] {
        state.objects.get_mut(&id).expect("criatura").summoning_sick = false;
    }
    state.active_player = P1;
    state.priority_player = P1;
    state.phase = Phase::DeclareAttackers;
    let can_attack = |id: ObjectId| {
        let mut probe = state.clone();
        let mut events = Vec::new();
        declare_attackers(&mut probe, &[(id, AttackTarget::Player(P0))], &mut events).is_ok()
    };
    let time_counters = state
        .objects
        .values()
        .find(|o| o.name == "Chronomantic Escape" && o.zone == Zone::Exile)
        .map(|o| {
            o.counters
                .get(&engine::types::counter::CounterType::Time)
                .copied()
                .unwrap_or(0)
        });
    (
        (can_attack(early), can_attack(late), time_counters),
        state.restrictions.clone(),
    )
}

/// CR 508.1c + CR 611.2c: até o próximo turno de P0, nenhuma criatura de P1
/// pode atacá-lo, inclusive a que entrou depois; a carta vai para o exílio com
/// três marcadores de tempo.
#[test]
fn chronomantic_escape_stops_every_creature_attacking_you_even_later_ones() {
    let (outcome, restrictions) = chronomantic_escape_with(true);
    assert_eq!(outcome, (false, false, Some(3)));
    // CR 611.2a: "until your next turn" acaba quando o próximo turno de P0 começa.
    use engine::types::ability::{GameRestriction, RestrictionExpiry};
    assert!(
        restrictions.iter().any(|r| matches!(
            r,
            GameRestriction::ProhibitActivity {
                expiry: RestrictionExpiry::UntilPlayerNextTurn { player },
                ..
            } if *player == P0
        )),
        "{restrictions:?}"
    );
}

/// Controle: sem a mágica, as duas criaturas de P1 podem atacar P0.
#[test]
fn chronomantic_escape_absent_leaves_attacks_legal() {
    assert_eq!(chronomantic_escape(false), (true, true, None));
}

// ---------------------------------------------------------------------------
// Remover marcadores "do meio de" uma população (CR 608.2d + CR 107.1c): o
// controlador escolhe permanente por permanente, com um limite total
// compartilhado, e "removed this way" conta a soma.
// ---------------------------------------------------------------------------

const GALLOPING_LIZROG: &str = "Trample\nWhen this creature enters, you may remove any number of \
+1/+1 counters from among creatures you control. If you do, put twice that many +1/+1 counters \
on this creature.";

/// Responde às perguntas de remoção de marcadores com a quantidade que
/// `take` dá ao nome da permanente oferecida (0 quando não está na lista) e
/// devolve os nomes oferecidos, na ordem.
fn answer_counter_removals(
    runner: &mut GameRunner,
    accept: bool,
    take: &[(&str, u32)],
    target: Option<ObjectId>,
    mut finished: impl FnMut(&GameRunner) -> bool,
) -> Vec<String> {
    use engine::types::game_state::CounterRemoveChoice;
    let mut offered = Vec::new();
    for _ in 0..60 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::RemoveCountersChoice {
                source_id,
                available,
                max_total,
                ..
            } => {
                let name = st.objects[source_id].name.clone();
                let wanted = take
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or(0, |(_, count)| *count);
                let (kind, there) = available[0].clone();
                let count = wanted.min(there).min(max_total.unwrap_or(u32::MAX));
                offered.push(name);
                GameAction::ChooseCountersToRemove {
                    selections: if count == 0 {
                        vec![]
                    } else {
                        vec![CounterRemoveChoice {
                            counter_type: kind,
                            count,
                        }]
                    },
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::TargetSelection { .. } if target.is_some() => GameAction::ChooseTarget {
                target: target.map(engine::types::ability::TargetRef::Object),
            },
            WaitingFor::Priority { .. } if finished(runner) => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    offered
}

/// P0 controla Urso (2 marcadores +1/+1) e Lobo (1) e conjura Galloping
/// Lizrog. Devolve os marcadores do Lizrog, do Urso e do Lobo depois do
/// gatilho, e quais criaturas foram oferecidas.
fn galloping_lizrog(accept: bool, take: &[(&str, u32)]) -> ((u32, u32, u32), Vec<String>) {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P0, "Urso", 2, 2).id();
    let wolf = scenario.add_creature(P0, "Lobo", 2, 2).id();
    let lizrog = scenario
        .add_creature_to_hand_from_oracle(P0, "Galloping Lizrog", 3, 3, GALLOPING_LIZROG)
        .id();
    let mut runner = scenario.build();
    for (id, n) in [(bear, 2), (wolf, 1)] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .expect("criatura")
            .counters
            .insert(CounterType::Plus1Plus1, n);
    }
    assert!(try_cast(&mut runner, lizrog), "conjura o Lizrog");
    let offered = answer_counter_removals(&mut runner, accept, take, None, |r| {
        r.state().stack.is_empty() && r.state().objects[&lizrog].zone == Zone::Battlefield
    });
    (
        (
            plus_counters(&runner, lizrog),
            plus_counters(&runner, bear),
            plus_counters(&runner, wolf),
        ),
        offered,
    )
}

/// CR 608.2d + CR 608.2h: tirando 2 do Urso e 1 do Lobo, foram removidos 3,
/// e o Lizrog recebe o dobro, 6.
#[test]
fn galloping_lizrog_removes_from_among_creatures_and_doubles_the_total() {
    let (counters, offered) = galloping_lizrog(true, &[("Urso", 2), ("Lobo", 1)]);
    assert_eq!(counters, (6, 0, 0));
    assert_eq!(offered, vec!["Urso".to_string(), "Lobo".to_string()]);
}

/// Controle: tirando só 1 do Lobo, o Lizrog recebe 2 e o Urso fica com os
/// dele; recusando, ninguém é oferecido e nada muda.
#[test]
fn galloping_lizrog_counts_only_what_was_removed() {
    assert_eq!(galloping_lizrog(true, &[("Lobo", 1)]).0, (2, 2, 0));
    let (counters, offered) = galloping_lizrog(false, &[("Urso", 2)]);
    assert_eq!(counters, (0, 2, 1));
    assert!(offered.is_empty(), "{offered:?}");
}

const SENSATIONAL_SPIDER_MAN: &str =
    "Whenever Sensational Spider-Man attacks, tap target creature \
defending player controls and put a stun counter on it. Then you may remove up to three stun \
counters from among all permanents. Draw cards equal to the number of stun counters removed this \
way.";

/// Sensational Spider-Man ataca; o alvo é o Alvo de P1. A Muralha de P1 já
/// tem 3 marcadores de atordoamento e a Sentinela de P0 tem 1. Devolve
/// quantas cartas P0 comprou, os marcadores que sobraram no Alvo, na
/// Muralha e na Sentinela, e quem foi oferecido.
fn sensational_spider_man(
    accept: bool,
    take: &[(&str, u32)],
) -> (u32, (u32, u32, u32), Vec<String>) {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spidey = scenario
        .add_creature_from_oracle(P0, "Sensational Spider-Man", 3, 3, SENSATIONAL_SPIDER_MAN)
        .id();
    let sentinel = scenario.add_creature(P0, "Sentinela", 1, 1).id();
    let target = scenario.add_creature(P1, "Alvo", 2, 2).id();
    let wall = scenario.add_creature(P1, "Muralha", 0, 4).id();
    for _ in 0..5 {
        scenario.add_card_to_library_top(P0, "Carta");
    }
    let mut runner = scenario.build();
    for (id, n) in [(wall, 3), (sentinel, 1)] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .expect("permanente")
            .counters
            .insert(CounterType::Stun, n);
    }
    runner
        .state_mut()
        .objects
        .get_mut(&spidey)
        .expect("Spider-Man")
        .summoning_sick = false;
    let hand_before = runner.state().players[0].hand.len() as u32;
    runner.advance_to_combat();
    let mut declared = false;
    let mut offered = Vec::new();
    for _ in 0..20 {
        if let WaitingFor::DeclareAttackers { .. } = runner.state().waiting_for {
            declared = true;
            runner
                .act(GameAction::DeclareAttackers {
                    attacks: vec![(spidey, engine::game::combat::AttackTarget::Player(P1))],
                    bands: vec![],
                })
                .expect("ataca");
            offered = answer_counter_removals(&mut runner, accept, take, Some(target), |r| {
                r.state().stack.is_empty()
            });
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    assert!(declared, "chegou à declaração de atacantes");
    let stun = |id: ObjectId| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Stun)
            .copied()
            .unwrap_or(0)
    };
    (
        runner.state().players[0].hand.len() as u32 - hand_before,
        (stun(target), stun(wall), stun(sentinel)),
        offered,
    )
}

/// CR 608.2d: o limite de três vale para a soma. As permanentes são
/// oferecidas uma a uma (Sentinela, Alvo, Muralha); depois de 1 da Sentinela
/// e 1 do Alvo, a Muralha só pode perder mais 1. P0 compra 3.
#[test]
fn sensational_spider_man_caps_the_shared_total_at_three() {
    let (drawn, left, offered) =
        sensational_spider_man(true, &[("Sentinela", 1), ("Alvo", 1), ("Muralha", 3)]);
    assert_eq!(drawn, 3);
    assert_eq!(left, (0, 2, 0));
    assert_eq!(offered, vec!["Sentinela", "Alvo", "Muralha"]);
}

/// Controle: pedindo 4 da Muralha, só saem 3 (o limite); recusando, P0 não
/// compra e o Alvo fica atordoado.
#[test]
fn sensational_spider_man_never_exceeds_three_and_may_decline() {
    let (drawn, left, _) = sensational_spider_man(true, &[("Muralha", 4)]);
    assert_eq!(drawn, 3);
    assert_eq!(left, (1, 0, 1));
    let (drawn, left, offered) = sensational_spider_man(false, &[("Muralha", 3)]);
    assert_eq!(drawn, 0);
    assert_eq!(left, (1, 3, 1));
    assert!(offered.is_empty(), "{offered:?}");
}

const SLIPPERY_BOGBONDER: &str = "Flash\nHexproof\nWhen this creature enters, put a hexproof \
counter on target creature. Then move any number of counters from among creatures you control \
onto that creature.";

/// P0 controla Urso (2 marcadores +1/+1), Lobo (1 +1/+1) e o Alvo, e
/// conjura Slippery Bogbonder mirando o Alvo. `take` diz quantos marcadores
/// cada criatura oferecida passa ao Alvo. Devolve os +1/+1 do Alvo, do Urso e
/// do Lobo, os marcadores de hexproof do Alvo e quem foi oferecido.
fn slippery_bogbonder(take: &[(&str, u32)]) -> ((u32, u32, u32, u32), Vec<String>) {
    use engine::types::counter::CounterType;
    use engine::types::game_state::CounterMoveChoice;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P0, "Urso", 2, 2).id();
    let wolf = scenario.add_creature(P0, "Lobo", 2, 2).id();
    let target = scenario.add_creature(P0, "Alvo", 1, 1).id();
    let frog = scenario
        .add_creature_to_hand_from_oracle(P0, "Slippery Bogbonder", 1, 1, SLIPPERY_BOGBONDER)
        .id();
    let mut runner = scenario.build();
    for (id, n) in [(bear, 2), (wolf, 1)] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .expect("criatura")
            .counters
            .insert(CounterType::Plus1Plus1, n);
    }
    assert!(try_cast(&mut runner, frog), "conjura o Bogbonder");
    let mut offered = Vec::new();
    for _ in 0..60 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::MoveCountersDistribution {
                source_id,
                available,
                destinations,
                ..
            } => {
                let name = st.objects[source_id].name.clone();
                let wanted = take
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map_or(0, |(_, count)| *count);
                let (kind, there) = available[0].clone();
                offered.push(name);
                GameAction::ChooseCounterMoveDistribution {
                    selections: if wanted == 0 {
                        vec![]
                    } else {
                        vec![CounterMoveChoice {
                            destination_id: destinations[0],
                            counter_type: kind,
                            count: wanted.min(there),
                        }]
                    },
                }
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(target)),
                }
            }
            WaitingFor::Priority { .. }
                if st.stack.is_empty() && st.objects[&frog].zone == Zone::Battlefield =>
            {
                break
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let hexproof = runner.state().objects[&target]
        .counters
        .iter()
        .filter(|(kind, _)| kind.as_str() == "hexproof")
        .map(|(_, n)| *n)
        .sum();
    (
        (
            plus_counters(&runner, target),
            plus_counters(&runner, bear),
            plus_counters(&runner, wolf),
            hexproof,
        ),
        offered,
    )
}

/// CR 122.5 + CR 608.2d: o Urso e o Lobo são oferecidos um a um e passam os
/// marcadores ao Alvo, que também recebe o de hexproof.
#[test]
fn slippery_bogbonder_gathers_counters_from_among_your_creatures() {
    let (counters, offered) = slippery_bogbonder(&[("Urso", 2), ("Lobo", 1)]);
    assert_eq!(counters, (3, 0, 0, 1));
    assert_eq!(offered, vec!["Urso".to_string(), "Lobo".to_string()]);
}

/// Controle: sem mover nada, o Alvo só tem o marcador de hexproof e as outras
/// criaturas ficam com os delas; o próprio Alvo nunca é oferecido como origem.
#[test]
fn slippery_bogbonder_moves_only_what_is_chosen() {
    let (counters, offered) = slippery_bogbonder(&[("Lobo", 1)]);
    assert_eq!(counters, (1, 2, 0, 1));
    assert!(!offered.iter().any(|name| name == "Alvo"), "{offered:?}");
}

const RADIATE: &str = "Choose target instant or sorcery spell that targets only a single \
permanent or player. Copy that spell for each other permanent or player the spell could target. \
Each copy targets a different one of those permanents and players.";

/// P0 conjura Choque ("deals 2 damage to any target") no Alvo de P1 e, se
/// `radiate`, responde com Radiate mirando o Choque. Em campo: Mio (P0), Alvo
/// e Outro (P1), todos 2/2, e um terreno de P1. Devolve as vidas de P0 e P1,
/// quem continua em campo (Mio, Alvo, Outro, terreno) e o maior tamanho da
/// pilha.
fn radiate(cast_radiate: bool) -> ((i32, i32), (bool, bool, bool, bool), usize) {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Mio", 2, 2).id();
    let target = scenario.add_creature(P1, "Alvo", 2, 2).id();
    let other = scenario.add_creature(P1, "Outro", 2, 2).id();
    let land = scenario
        .add_land_from_oracle(P1, "Terreno", "{T}: Add {R}.")
        .id();
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Choque", true, "Choque deals 2 damage to any target.")
        .id();
    let copier = scenario
        .add_spell_to_hand_from_oracle(P0, "Radiate", true, RADIATE)
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, shock), "conjura o Choque");
    let mut biggest = 0;
    let mut radiate_cast = !cast_radiate;
    for _ in 0..80 {
        let st = runner.state();
        biggest = biggest.max(st.stack.len());
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                let pick = if radiate_cast && st.objects[&copier].zone != Zone::Hand {
                    shock
                } else {
                    target
                };
                Some(GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(pick)),
                })
            }
            WaitingFor::Priority { .. } if !radiate_cast => None,
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => Some(GameAction::PassPriority),
            _ => Some(
                engine::ai_support::legal_actions(st)
                    .into_iter()
                    .next()
                    .expect("há uma ação legal"),
            ),
        };
        match action {
            Some(action) => runner.act(action).map(|_| ()).expect("ação aceita"),
            None => {
                radiate_cast = true;
                assert!(try_cast(&mut runner, copier), "conjura o Radiate");
            }
        }
    }
    let on_field = |id: ObjectId| runner.state().objects[&id].zone == Zone::Battlefield;
    (
        (life(&runner, P0), life(&runner, P1)),
        (
            on_field(mine),
            on_field(target),
            on_field(other),
            on_field(land),
        ),
        biggest,
    )
}

/// CR 707.10d: o Radiate copia o Choque para Mio, Outro, P0 e P1 (cada
/// outro alvo possível); o terreno não pode ser alvo e não recebe cópia.
#[test]
fn radiate_copies_the_spell_for_each_other_permanent_or_player_it_could_target() {
    let (lives, field, biggest) = radiate(true);
    assert_eq!(lives, (18, 18));
    assert_eq!(field, (false, false, false, true));
    assert_eq!(biggest, 5, "Choque e quatro cópias na pilha");
}

/// Controle: sem o Radiate, só o Alvo leva o Choque.
#[test]
fn radiate_absent_hits_only_the_original_target() {
    let (lives, field, biggest) = radiate(false);
    assert_eq!(lives, (20, 20));
    assert_eq!(field, (true, false, true, true));
    assert_eq!(biggest, 1);
}

const RADIANT_PERFORMER: &str = "Flash\nWhen this creature enters, if you cast it from your hand, \
choose target spell or ability that targets only a single permanent or player. Copy that spell \
or ability for each other permanent or player the spell or ability could target. Each copy \
targets a different one of those permanents and players.";

/// P0 tem Mio; P1 tem Alvo e Outro (todos 2/2). Se `respond`, P0 conjura
/// Choque no Alvo e responde com Radiant Performer (2/2, lampejo), cuja
/// habilidade de entrada mira o Choque; senão conjura o Performer primeiro,
/// sem mágica para mirar, e depois o Choque. Devolve as vidas de P0 e P1, quem
/// continua em campo (Mio, Alvo, Outro, Performer) e o maior tamanho da pilha.
fn radiant_performer(respond: bool) -> ((i32, i32), (bool, bool, bool, bool), usize) {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Mio", 2, 2).id();
    let target = scenario.add_creature(P1, "Alvo", 2, 2).id();
    let other = scenario.add_creature(P1, "Outro", 2, 2).id();
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Choque", true, "Choque deals 2 damage to any target.")
        .id();
    let performer = scenario
        .add_creature_to_hand_from_oracle(P0, "Radiant Performer", 2, 2, RADIANT_PERFORMER)
        .id();
    let mut runner = scenario.build();
    let mut queue = if respond {
        vec![shock, performer]
    } else {
        vec![performer, shock]
    };
    queue.reverse();
    let mut biggest = 0;
    for _ in 0..120 {
        let st = runner.state();
        biggest = biggest.max(st.stack.len());
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(target)),
            }),
            WaitingFor::TriggerTargetSelection { .. } => Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(shock)),
            }),
            // Responde ao Choque com o Performer ainda com o Choque na pilha;
            // na ordem inversa, espera a pilha esvaziar antes do Choque.
            WaitingFor::Priority { .. }
                if !queue.is_empty() && (respond || st.stack.is_empty()) =>
            {
                None
            }
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => Some(GameAction::PassPriority),
            _ => Some(
                engine::ai_support::legal_actions(st)
                    .into_iter()
                    .next()
                    .expect("há uma ação legal"),
            ),
        };
        match action {
            Some(action) => runner.act(action).map(|_| ()).expect("ação aceita"),
            None => {
                let next = queue.pop().expect("há o que conjurar");
                assert!(try_cast(&mut runner, next), "conjura");
            }
        }
    }
    let on_field = |id: ObjectId| runner.state().objects[&id].zone == Zone::Battlefield;
    (
        (life(&runner, P0), life(&runner, P1)),
        (
            on_field(mine),
            on_field(target),
            on_field(other),
            on_field(performer),
        ),
        biggest,
    )
}

/// CR 707.10d: a habilidade do Radiant Performer copia o Choque para Mio,
/// Outro, o próprio Performer, P0 e P1.
#[test]
fn radiant_performer_copies_the_chosen_spell_for_each_other_target() {
    let (lives, field, biggest) = radiant_performer(true);
    assert_eq!(lives, (18, 18));
    assert_eq!(field, (false, false, false, false));
    assert_eq!(biggest, 6, "Choque e cinco cópias na pilha");
}

/// Controle: sem mágica para mirar quando o Performer entra, nada é copiado
/// e o Choque só atinge o Alvo.
#[test]
fn radiant_performer_without_a_spell_to_copy_copies_nothing() {
    let (lives, field, biggest) = radiant_performer(false);
    assert_eq!(lives, (20, 20));
    assert_eq!(field, (true, false, true, true));
    assert!(biggest <= 2, "{biggest}");
}

const FRONTLINE_HEROISM: &str = "When this enchantment enters, create a 1/1 red Soldier creature \
token with haste.\nWhenever you cast a spell that targets only a single creature you control, \
create a 1/1 red Soldier creature token with haste, then copy that spell. The copy targets that \
token.";

/// P0 controla Frontline Heroism e o Alvo (2/2); P1 controla o Inimigo
/// (2/2). P0 conjura Crescer ("Target creature gets +3/+3 until end of
/// turn") no Alvo se `own`, senão no Inimigo. Devolve o poder do Alvo, do
/// Inimigo e de cada ficha Soldier de P0.
fn frontline_heroism(own: bool) -> (i32, i32, Vec<i32>) {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Frontline Heroism", FRONTLINE_HEROISM);
    let mine = scenario.add_creature(P0, "Alvo", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Inimigo", 2, 2).id();
    let growth = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Crescer",
            true,
            "Target creature gets +3/+3 until end of turn.",
        )
        .id();
    let mut runner = scenario.build();
    let pick = if own { mine } else { theirs };
    assert!(try_cast(&mut runner, growth), "conjura o Crescer");
    for _ in 0..60 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(pick)),
            },
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let power = |id: ObjectId| st.objects[&id].power.unwrap_or_default();
    let soldiers = st
        .battlefield
        .iter()
        .filter(|id| st.objects[id].name == "Soldier" && st.objects[id].controller == P0)
        .map(|id| power(*id))
        .collect();
    (power(mine), power(theirs), soldiers)
}

/// CR 707.10e: a mágica num criatura sua cria um Soldier e a cópia mira esse
/// Soldier, que fica 4/4; o Alvo recebe só o +3/+3 da original.
#[test]
fn frontline_heroism_copy_targets_the_new_token() {
    let (mine, theirs, soldiers) = frontline_heroism(true);
    assert_eq!((mine, theirs), (5, 2));
    assert_eq!(soldiers, vec![4]);
}

/// Controle: mirando a criatura do oponente, o gatilho não dispara: nem
/// ficha nem cópia.
#[test]
fn frontline_heroism_ignores_a_spell_on_an_opponents_creature() {
    let (mine, theirs, soldiers) = frontline_heroism(false);
    assert_eq!((mine, theirs), (2, 5));
    assert!(soldiers.is_empty(), "{soldiers:?}");
}

const CAPTURED_BY_THE_CONSULATE: &str = "Enchant creature you don't control\nEnchanted creature \
can't attack.\nWhenever an opponent casts a spell, if it has a single target, change the target \
to enchanted creature if able.";

/// P0 controla Captured by the Consulate presa ao Refém (2/2) de P1 e tem a
/// Guarda (2/2). Na vez de P1, P1 conjura `text` mirando a Guarda (e P0,
/// quando a mágica pede um jogador). Devolve as zonas da Guarda e do Refém e
/// a vida de P0.
fn captured_by_the_consulate(text: &str) -> (Zone, Zone, i32) {
    use engine::game::game_object::AttachTarget;
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let guard = scenario.add_creature(P0, "Guarda", 2, 2).id();
    let hostage = scenario.add_creature(P1, "Refém", 2, 2).id();
    let aura = scenario
        .add_enchantment_from_oracle(P0, "Captured by the Consulate", CAPTURED_BY_THE_CONSULATE)
        .with_subtypes(vec!["Aura"])
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P1, "Feitiço", true, text)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    {
        let st = runner.state_mut();
        st.objects.get_mut(&aura).unwrap().attached_to = Some(AttachTarget::Object(hostage));
        st.objects.get_mut(&hostage).unwrap().attachments.push(aura);
        st.active_player = P1;
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
        st.layers_dirty.mark_full();
    }
    assert!(try_cast(&mut runner, spell), "P1 conjura o feitiço");
    for _ in 0..60 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { selection, .. } => {
                let legal = &selection.current_legal_targets;
                let pick = [TargetRef::Object(guard), TargetRef::Player(P0)]
                    .into_iter()
                    .find(|t| legal.contains(t))
                    .expect("a Guarda ou P0 é alvo legal");
                GameAction::ChooseTarget { target: Some(pick) }
            }
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (
        st.objects[&guard].zone,
        st.objects[&hostage].zone,
        st.players[0].life,
    )
}

/// CR 115.7a: o raio do oponente com um único alvo troca de alvo para a
/// criatura encantada: o Refém morre e a Guarda fica.
#[test]
fn captured_by_the_consulate_redirects_a_single_target_spell() {
    assert_eq!(
        captured_by_the_consulate("Feitiço deals 2 damage to target creature."),
        (Zone::Battlefield, Zone::Graveyard, 20)
    );
}

/// Controle: com dois alvos a condição falha e nada muda de alvo.
#[test]
fn captured_by_the_consulate_leaves_a_two_target_spell_alone() {
    assert_eq!(
        captured_by_the_consulate(
            "Target creature gets -2/-2 until end of turn. Target player loses 2 life."
        ),
        (Zone::Graveyard, Zone::Battlefield, 18)
    );
}

/// Passa a prioridade (resolvendo o que estiver na pilha) até o segundo
/// principal de P0 com a pilha vazia; numa escolha, prefere a opção que cita
/// "Teste" (o tipo de planeswalker dos testes).
fn pass_to_postcombat_main(runner: &mut GameRunner) {
    for _ in 0..60 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { player } if player == P0)
        {
            return;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains("Teste"))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("há uma ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    panic!(
        "não chegou ao segundo principal: {:?}",
        runner.state().waiting_for
    );
}

const JAYAS_PHOENIX: &str = "Flying, haste\nWhenever this creature deals combat damage to a \
player or planeswalker, copy the next loyalty ability you activate this turn when you activate \
it. You may choose new targets for the copy.\nWhenever you cast a planeswalker spell, you may \
return this card from your graveyard to the battlefield.";

const DRAINING_WALKER: &str = "[−1]: Target player loses 2 life.";

/// P0 tem Jaya's Phoenix (2/2) e um planeswalker com "−1: Target player
/// loses 2 life". Se `attack`, a Fênix ataca P1 sem bloqueio; no segundo
/// principal P0 ativa o −1 mirando P1. Devolve a vida de P1.
fn jayas_phoenix(attack: bool) -> i32 {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let phoenix = scenario
        .add_creature_from_oracle(P0, "Jaya's Phoenix", 2, 2, JAYAS_PHOENIX)
        .id();
    let walker = scenario
        .add_planeswalker_from_oracle(P0, "Andarilho", "Teste", 3, DRAINING_WALKER)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    let attacks = if attack {
        vec![(phoenix, AttackTarget::Player(P1))]
    } else {
        Vec::new()
    };
    runner.declare_attackers(&attacks).expect("declara ataque");
    pass_to_postcombat_main(&mut runner);
    runner
        .act(GameAction::ActivateAbility {
            source_id: walker,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa o −1");
    for _ in 0..60 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                }
            }
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("há uma ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    life(&runner, P1)
}

/// CR 603.7: depois do dano de combate, o −1 ativado no mesmo turno é
/// copiado: 2 do ataque + 2 do −1 + 2 da cópia.
#[test]
fn jayas_phoenix_copies_the_next_loyalty_ability() {
    assert_eq!(jayas_phoenix(true), 14);
}

/// Controle: sem dano de combate não há cópia: só os 2 do −1.
#[test]
fn jayas_phoenix_without_combat_damage_copies_nothing() {
    assert_eq!(jayas_phoenix(false), 18);
}

const DAUNTLESS_BODYGUARD: &str = "As this creature enters, choose another creature you \
control.\nSacrifice this creature: The chosen creature gains indestructible until end of turn.";

const TYRANNICAL_PITLORD_TEXT: &str = "Flying, trample\nAs this creature enters, choose another \
creature you control.\nThe chosen creature gets +3/+3 and has flying.\nWhen this creature leaves \
the battlefield, sacrifice the chosen creature.";

/// P0 conjura `name` (texto `text`) com Alvo e Outro (2/2) no campo e, na
/// escolha de quando entra, escolhe o Alvo (`pick_first`) ou o Outro. P0 tem
/// ainda na mão a instantânea Matar ("Destroy target creature."), devolvida
/// por último.
fn cast_with_entry_choice(
    name: &str,
    text: &str,
    pick_first: bool,
) -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let first = scenario.add_creature(P0, "Alvo", 2, 2).id();
    let second = scenario.add_creature(P0, "Outro", 2, 2).id();
    let host = scenario
        .add_creature_to_hand_from_oracle(P0, name, 2, 1, text)
        .id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Matar", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, host), "conjura {name}");
    let pick = if pick_first { first } else { second };
    let mut prompted = false;
    for _ in 0..40 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::ChooseObjectsSelection { .. } => {
                prompted = true;
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(pick)],
                }
            }
            WaitingFor::Priority { .. }
                if st.stack.is_empty() && st.objects[&host].zone == Zone::Battlefield =>
            {
                break;
            }
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("a conjuração segue");
    }
    assert!(prompted, "a escolha de quando entra é pedida");
    (runner, host, first, second, kill)
}

/// Passa a prioridade até a pilha esvaziar, respondendo um alvo com `target`.
fn resolve_stack_choosing(runner: &mut GameRunner, target: Option<ObjectId>) {
    use engine::types::ability::TargetRef;
    for _ in 0..40 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: target.map(TargetRef::Object),
            },
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("a pilha resolve");
    }
}

/// Sacrifica o Dauntless Bodyguard e devolve se o Alvo e o Outro ficaram
/// indestrutíveis, e a zona do Bodyguard.
fn dauntless_bodyguard(pick_first: bool) -> (bool, bool, Zone) {
    use engine::types::keywords::Keyword;
    let (mut runner, bodyguard, first, second, _) =
        cast_with_entry_choice("Dauntless Bodyguard", DAUNTLESS_BODYGUARD, pick_first);
    assert!(activate(&mut runner, bodyguard, 0), "sacrifica o Bodyguard");
    resolve_stack_choosing(&mut runner, None);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let st = runner.state();
    let indestructible = |id: ObjectId| st.objects[&id].has_keyword(&Keyword::Indestructible);
    (
        indestructible(first),
        indestructible(second),
        st.objects[&bodyguard].zone,
    )
}

/// CR 607.2d + CR 400.7: a habilidade lê a escolha feita quando o Bodyguard
/// entrou, mesmo depois de ele ter sido sacrificado como custo: só a criatura
/// escolhida fica indestrutível.
#[test]
fn dauntless_bodyguard_protects_the_creature_chosen_as_it_entered() {
    assert_eq!(dauntless_bodyguard(true), (true, false, Zone::Graveyard));
}

/// Controle: escolhendo a outra criatura, é ela que fica indestrutível.
#[test]
fn dauntless_bodyguard_follows_a_different_choice() {
    assert_eq!(dauntless_bodyguard(false), (false, true, Zone::Graveyard));
}

/// P0 destrói o próprio Pitlord com Matar; o gatilho de deixar o campo
/// sacrifica a criatura escolhida. Devolve as zonas do Alvo e do Outro.
fn tyrannical_pitlord_leaves(pick_first: bool) -> (Zone, Zone) {
    let (mut runner, pitlord, first, second, kill) =
        cast_with_entry_choice("Tyrannical Pitlord", TYRANNICAL_PITLORD_TEXT, pick_first);
    assert!(try_cast(&mut runner, kill), "conjura Matar");
    resolve_stack_choosing(&mut runner, Some(pitlord));
    let st = runner.state();
    assert_eq!(
        st.objects[&pitlord].zone,
        Zone::Graveyard,
        "o Pitlord morreu"
    );
    (st.objects[&first].zone, st.objects[&second].zone)
}

/// CR 607.2d + CR 603.10a: ao deixar o campo, o Pitlord sacrifica a criatura
/// que escolheu quando entrou, e só ela.
#[test]
fn tyrannical_pitlord_sacrifices_the_chosen_creature_when_it_leaves() {
    assert_eq!(
        tyrannical_pitlord_leaves(true),
        (Zone::Graveyard, Zone::Battlefield)
    );
}

/// Controle: com a outra escolha, a outra criatura é a sacrificada.
#[test]
fn tyrannical_pitlord_sacrifice_follows_a_different_choice() {
    assert_eq!(
        tyrannical_pitlord_leaves(false),
        (Zone::Battlefield, Zone::Graveyard)
    );
}

// ---------------------------------------------------------------------------
// cel43 — alvo jogador filtrado por oração relativa numa proibição de conjurar
// ---------------------------------------------------------------------------

const HOPE_OF_GHIRAPUR: &str = "Flying\nSacrifice this creature: Until your next turn, target player who was dealt combat damage by this creature this turn can't cast noncreature spells.";

/// Hope of Ghirapur ataca P1 (ou não), e P0 tenta sacrificá-la mirando P1.
/// Devolve (ativação aceita, P1 conseguiu conjurar a mágica não criatura).
fn hope_of_ghirapur(attacks: bool) -> (bool, bool) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let hope = scenario
        .add_creature_from_oracle(P0, "Hope of Ghirapur", 1, 1, HOPE_OF_GHIRAPUR)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P1, "Pensar", true, "Draw a card.")
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    let declared: Vec<_> = if attacks {
        vec![(hope, AttackTarget::Player(P1))]
    } else {
        Vec::new()
    };
    runner.declare_attackers(&declared).expect("declara ataque");
    for _ in 0..40 {
        if runner.state().phase == Phase::PostCombatMain
            && matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0)
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueio");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    assert_eq!(life(&runner, P1), if attacks { 19 } else { 20 });
    // CR 115.1: sem jogador legal para o alvo, a ativação é recusada.
    let activated = if attacks {
        runner.activate(hope, 0).target_player(P1).resolve();
        true
    } else {
        runner
            .act(GameAction::ActivateAbility {
                source_id: hope,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .is_ok()
    };
    resolve_stack(&mut runner);
    // P0 passa com a pilha vazia: P1 recebe a prioridade no mesmo passo.
    runner.act(GameAction::PassPriority).expect("P0 passa");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { player } if player == P1
    ));
    (activated, try_cast(&mut runner, spell))
}

/// CR 115.1 + CR 608.2c: o jogador que levou dano de combate de Hope of
/// Ghirapur é um alvo legal e fica sem conjurar mágicas não criatura.
#[test]
fn hope_of_ghirapur_stops_the_damaged_player_casting_noncreature_spells() {
    assert_eq!(hope_of_ghirapur(true), (true, false));
}

/// CR 115.1: sem dano de combate dela, ninguém é alvo legal; a ativação é
/// recusada e P1 conjura normalmente.
#[test]
fn hope_of_ghirapur_without_combat_damage_has_no_legal_target() {
    assert_eq!(hope_of_ghirapur(false), (false, true));
}

// ---------------------------------------------------------------------------
// cel44 — reselecionar o alvo de ataque de cada criatura atacante
// ---------------------------------------------------------------------------

const WINDSHAPER_PLANETAR: &str = "Flash\nFlying\nWhen this creature enters during the declare attackers step, for each attacking creature, you may reselect which player or permanent that creature is attacking. (It can't attack its controller or their permanents.)";

/// Duas criaturas de P0 atacam P1 numa mesa de três; P0 conjura Windshaper
/// Planetar no passo de declarar atacantes. `accept` responde ao "you may" de
/// cada atacante; quem aceita manda a primeira criatura para P2 e mantém a
/// segunda em P1. Devolve (alvo da primeira, alvo da segunda, criaturas que
/// receberam a pergunta de destino).
fn windshaper_planetar(
    accept: bool,
) -> (
    engine::game::combat::AttackTarget,
    engine::game::combat::AttackTarget,
    Vec<ObjectId>,
) {
    use engine::game::combat::AttackTarget;
    const P2: PlayerId = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let first = scenario.add_creature(P0, "Primeira", 2, 2).id();
    let second = scenario.add_creature(P0, "Segunda", 2, 2).id();
    let planetar = scenario
        .add_creature_to_hand_from_oracle(P0, "Windshaper Planetar", 2, 2, WINDSHAPER_PLANETAR)
        .from_oracle_text_with_keywords(&["Flash", "Flying"], WINDSHAPER_PLANETAR)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (first, AttackTarget::Player(P1)),
            (second, AttackTarget::Player(P1)),
        ])
        .expect("declara os ataques");
    assert_eq!(runner.state().phase, Phase::DeclareAttackers);
    runner.cast(planetar).commit();
    let mut asked = Vec::new();
    for _ in 0..40 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. }
                if st.stack.is_empty() && st.objects[&planetar].zone == Zone::Battlefield =>
            {
                break;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::EntryAttackTargetChoice { object_id, .. } => {
                asked.push(*object_id);
                let target = if *object_id == first {
                    AttackTarget::Player(P2)
                } else {
                    AttackTarget::Player(P1)
                };
                GameAction::ChooseEntryAttackTarget { target }
            }
            other => panic!("pergunta inesperada: {other:?}"),
        };
        runner.act(action).expect("ação legal");
    }
    assert_eq!(runner.state().phase, Phase::DeclareAttackers);
    let combat = runner.state().combat.as_ref().expect("combate");
    let target_of = |id: ObjectId| {
        combat
            .attackers
            .iter()
            .find(|info| info.object_id == id)
            .map(|info| info.attack_target)
            .expect("segue atacando")
    };
    (target_of(first), target_of(second), asked)
}

/// CR 508.7 + CR 608.2c: cada criatura atacante recebe a sua pergunta, e a
/// reescolha vale só para a criatura daquela volta.
#[test]
fn windshaper_planetar_reselects_each_attacking_creature_separately() {
    use engine::game::combat::AttackTarget;
    let (first, second, mut asked) = windshaper_planetar(true);
    assert_eq!(first, AttackTarget::Player(PlayerId(2)));
    assert_eq!(second, AttackTarget::Player(P1));
    asked.sort();
    asked.dedup();
    assert_eq!(asked.len(), 2, "uma pergunta por atacante: {asked:?}");
}

/// Controle: recusando o "you may", nenhum ataque muda.
#[test]
fn windshaper_planetar_declined_keeps_every_attack() {
    use engine::game::combat::AttackTarget;
    let (first, second, asked) = windshaper_planetar(false);
    assert_eq!(first, AttackTarget::Player(P1));
    assert_eq!(second, AttackTarget::Player(P1));
    assert!(asked.is_empty(), "{asked:?}");
}

const TUVOK: &str = "Flash\nWhen Tuvok enters during the declare attackers step, choose up to two target attacking creatures. For each of them, you may reselect which player or permanent that creature is attacking. (A creature can't attack its controller.)";

/// Tuvok, Chief Tactical Officer: três atacantes contra P1, os dois primeiros
/// escolhidos como alvo. Aceitando, o primeiro passa a atacar P2 e o segundo
/// fica em P1. Devolve o alvo de ataque de cada atacante e quem foi perguntado.
fn tuvok(accept: bool) -> ([engine::game::combat::AttackTarget; 3], Vec<ObjectId>) {
    use engine::game::combat::AttackTarget;
    const P2: PlayerId = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let first = scenario.add_creature(P0, "Primeira", 2, 2).id();
    let second = scenario.add_creature(P0, "Segunda", 2, 2).id();
    let third = scenario.add_creature(P0, "Terceira", 2, 2).id();
    let tuvok = scenario
        .add_creature_to_hand_from_oracle(P0, "Tuvok, Chief Tactical Officer", 3, 3, TUVOK)
        .from_oracle_text_with_keywords(&["Flash"], TUVOK)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (first, AttackTarget::Player(P1)),
            (second, AttackTarget::Player(P1)),
            (third, AttackTarget::Player(P1)),
        ])
        .expect("declara os ataques");
    assert_eq!(runner.state().phase, Phase::DeclareAttackers);
    runner.cast(tuvok).commit();
    let mut asked = Vec::new();
    for _ in 0..40 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. }
                if st.stack.is_empty() && st.objects[&tuvok].zone == Zone::Battlefield =>
            {
                break;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::SelectTargets {
                    targets: vec![
                        engine::types::ability::TargetRef::Object(first),
                        engine::types::ability::TargetRef::Object(second),
                    ],
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::EntryAttackTargetChoice { object_id, .. } => {
                asked.push(*object_id);
                let target = if *object_id == first {
                    AttackTarget::Player(P2)
                } else {
                    AttackTarget::Player(P1)
                };
                GameAction::ChooseEntryAttackTarget { target }
            }
            other => panic!("pergunta inesperada: {other:?}"),
        };
        runner.act(action).expect("ação legal");
    }
    assert_eq!(runner.state().phase, Phase::DeclareAttackers);
    let combat = runner.state().combat.as_ref().expect("combate");
    let target_of = |id: ObjectId| {
        combat
            .attackers
            .iter()
            .find(|info| info.object_id == id)
            .map(|info| info.attack_target)
            .expect("segue atacando")
    };
    (
        [target_of(first), target_of(second), target_of(third)],
        asked,
    )
}

/// CR 508.7 + CR 608.2c: cada criatura escolhida como alvo recebe a sua
/// pergunta; a que não foi escolhida não é perguntada nem muda.
#[test]
fn tuvok_reselects_each_chosen_attacker_separately() {
    use engine::game::combat::AttackTarget;
    let (targets, mut asked) = tuvok(true);
    assert_eq!(
        targets,
        [
            AttackTarget::Player(PlayerId(2)),
            AttackTarget::Player(P1),
            AttackTarget::Player(P1)
        ]
    );
    asked.sort();
    asked.dedup();
    assert_eq!(asked.len(), 2, "uma pergunta por alvo: {asked:?}");
}

/// Controle: recusando o "you may", nenhum ataque muda.
#[test]
fn tuvok_declined_keeps_every_attack() {
    use engine::game::combat::AttackTarget;
    let (targets, asked) = tuvok(false);
    assert_eq!(targets, [AttackTarget::Player(P1); 3]);
    assert!(asked.is_empty(), "{asked:?}");
}

// ---------------------------------------------------------------------------
// Rumbling Ruin — "When this creature enters, count the number of +1/+1
// counters on creatures you control. Creatures your opponents control with
// power less than or equal to that number can't block this turn."
// Seismic Stomp (classe) — "Creatures without flying can't block this turn."
// ---------------------------------------------------------------------------

const RUMBLING_RUIN: &str = "When this creature enters, count the number of +1/+1 counters on creatures you control. Creatures your opponents control with power less than or equal to that number can't block this turn.";

/// O que muda no tabuleiro depois que o efeito resolveu.
#[derive(Clone, Copy, PartialEq)]
enum AfterResolution {
    Nothing,
    /// Mais três marcadores +1/+1 no Lobo de P0 (o número contado não muda).
    MoreCounters,
    /// Uma criatura 1/1 "Novo" de P1 entra no campo.
    NewCreature,
    /// A criatura de P1 com esse nome ganha esse bônus de poder até o fim do
    /// turno (camada 7c).
    PowerBonus(&'static str, i32),
    /// A criatura de P1 com esse nome recebe um marcador +1/+1 (camada 7c).
    CounterOn(&'static str),
}

/// Põe no campo, depois da resolução, uma criatura `name` de P1 (1/1, sem
/// voar) e devolve a sua id.
fn new_p1_creature(runner: &mut GameRunner, name: &str) -> ObjectId {
    use engine::types::card_type::CoreType;
    let state = runner.state_mut();
    let card_id = engine::types::identifiers::CardId(state.next_object_id);
    let id =
        engine::game::zones::create_object(state, card_id, P1, name.to_string(), Zone::Battlefield);
    let obj = state.objects.get_mut(&id).unwrap();
    obj.card_types.core_types.push(CoreType::Creature);
    obj.base_card_types = obj.card_types.clone();
    obj.power = Some(1);
    obj.toughness = Some(1);
    obj.base_power = Some(1);
    obj.base_toughness = Some(1);
    state.layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(state);
    id
}

/// Passa a prioridade até a pilha esvaziar.
fn settle_stack(runner: &mut GameRunner) {
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    panic!("a pilha não esvaziou");
}

/// O Lobo de P0 ataca P1; devolve se o bloqueio de `blocker` foi aceito.
fn lobo_blocked_by(runner: &mut GameRunner, lobo: ObjectId, blocker: ObjectId) -> bool {
    use engine::game::combat::AttackTarget;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(lobo, AttackTarget::Player(P1))])
        .expect("ataca");
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
        }
    }
    runner.declare_blockers(&[(blocker, lobo)]).is_ok()
}

/// Rumbling Ruin entra (com `cast`) com dois marcadores +1/+1 entre as
/// criaturas de P0; `after` muda o tabuleiro; devolve, para cada criatura de
/// P1 nomeada em `blocker`, se ela pôde bloquear o Lobo.
fn rumbling_ruin(cast: bool, after: AfterResolution, blocker: &str) -> bool {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let lobo = s.add_creature(P0, "Lobo", 1, 1).id();
    s.with_counter(lobo, CounterType::Plus1Plus1, 2);
    let mut p1 = std::collections::HashMap::new();
    p1.insert("Dois", s.add_creature(P1, "Dois", 2, 2).id());
    p1.insert("Tres", s.add_creature(P1, "Tres", 3, 3).id());
    let ruin = s
        .add_creature_to_hand_from_oracle(P0, "Rumbling Ruin", 6, 6, RUMBLING_RUIN)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if cast {
        assert!(try_cast(&mut runner, ruin), "conjura");
        settle_stack(&mut runner);
    }
    match after {
        AfterResolution::Nothing => {}
        AfterResolution::MoreCounters => {
            let state = runner.state_mut();
            *state
                .objects
                .get_mut(&lobo)
                .unwrap()
                .counters
                .entry(CounterType::Plus1Plus1)
                .or_insert(0) += 3;
            state.layers_dirty.mark_full();
            engine::game::layers::evaluate_layers(state);
        }
        AfterResolution::NewCreature => {
            let novo = new_p1_creature(&mut runner, "Novo");
            p1.insert("Novo", novo);
        }
        AfterResolution::PowerBonus(name, value) => {
            use engine::types::ability::{ContinuousModification, Duration, TargetFilter};
            let id = p1[name];
            let state = runner.state_mut();
            state.add_transient_continuous_effect(
                lobo,
                P0,
                Duration::UntilEndOfTurn,
                TargetFilter::SpecificObject { id },
                vec![ContinuousModification::AddPower { value }],
                None,
            );
            state.layers_dirty.mark_full();
            engine::game::layers::evaluate_layers(state);
        }
        AfterResolution::CounterOn(name) => {
            let id = p1[name];
            let state = runner.state_mut();
            *state
                .objects
                .get_mut(&id)
                .unwrap()
                .counters
                .entry(CounterType::Plus1Plus1)
                .or_insert(0) += 1;
            state.layers_dirty.mark_full();
            engine::game::layers::evaluate_layers(state);
        }
    }
    let blocker = p1[blocker];
    lobo_blocked_by(&mut runner, lobo, blocker)
}

/// CR 608.2h: o número (2) é contado na resolução; a criatura de poder 2 não
/// bloqueia e a de poder 3 bloqueia.
#[test]
fn rumbling_ruin_compares_power_with_the_counted_number() {
    assert!(!rumbling_ruin(true, AfterResolution::Nothing, "Dois"));
    assert!(rumbling_ruin(true, AfterResolution::Nothing, "Tres"));
}

/// CR 608.2h: marcadores que chegam depois não mudam o número contado — a
/// criatura de poder 3 continua podendo bloquear.
#[test]
fn rumbling_ruin_number_stays_fixed_after_resolution() {
    assert!(rumbling_ruin(true, AfterResolution::MoreCounters, "Tres"));
}

/// CR 611.2c: "can't block" não muda características, então o conjunto é
/// relido: a criatura que entra depois, com poder 1, não bloqueia.
#[test]
fn rumbling_ruin_population_stays_live() {
    assert!(!rumbling_ruin(true, AfterResolution::NewCreature, "Novo"));
}

/// CR 613.11 + CR 611.2c: a restrição é um efeito de regra de jogo, aplicado
/// depois das camadas de P/T, então compara o poder final. A criatura de poder
/// 3 que encolhe para 2 depois da resolução não bloqueia; a de poder 2 que
/// cresce para 3, por bônus ou por marcador, bloqueia.
#[test]
fn rumbling_ruin_reads_power_after_layer_seven() {
    assert!(!rumbling_ruin(
        true,
        AfterResolution::PowerBonus("Tres", -1),
        "Tres"
    ));
    assert!(rumbling_ruin(
        true,
        AfterResolution::PowerBonus("Dois", 1),
        "Dois"
    ));
    assert!(rumbling_ruin(
        true,
        AfterResolution::CounterOn("Dois"),
        "Dois"
    ));
}

/// Controle: sem o Rumbling Ruin, a criatura de poder 2 bloqueia.
#[test]
fn rumbling_ruin_control_without_the_trigger_blocks() {
    assert!(rumbling_ruin(false, AfterResolution::Nothing, "Dois"));
}

/// CR 611.2c + CR 509.1b: "Creatures without flying can't block this turn"
/// (Seismic Stomp) alcança a criatura sem voar que entra depois da resolução;
/// o controle sem a mágica bloqueia.
#[test]
fn broadcast_cant_block_reaches_a_creature_that_enters_later() {
    let stomp = |cast: bool| {
        let mut s = GameScenario::new();
        s.at_phase(Phase::PreCombatMain);
        let lobo = s.add_creature(P0, "Lobo", 2, 2).id();
        let spell = s
            .add_spell_to_hand_from_oracle(
                P0,
                "Seismic Stomp",
                false,
                "Creatures without flying can't block this turn.",
            )
            .with_mana_cost(free())
            .id();
        let mut runner = s.build();
        if cast {
            assert!(try_cast(&mut runner, spell), "conjura");
            settle_stack(&mut runner);
        }
        let novo = new_p1_creature(&mut runner, "Novo");
        lobo_blocked_by(&mut runner, lobo, novo)
    };
    assert!(!stomp(true));
    assert!(stomp(false));
}

// ---------------------------------------------------------------------------
// Auratouched Mage — When this creature enters, search your library for an
// Aura card that could enchant it. If this creature is still on the
// battlefield, put that Aura card onto the battlefield attached to it.
// Otherwise, reveal the Aura card and put it into your hand. Then shuffle.
// ---------------------------------------------------------------------------

const AURATOUCHED_MAGE: &str = "When this creature enters, search your library for an Aura card that could enchant it. If this creature is still on the battlefield, put that Aura card onto the battlefield attached to it. Otherwise, reveal the Aura card and put it into your hand. Then shuffle.";

/// Conjura o Auratouched Mage; com o gatilho de entrada na pilha, o Mage vai
/// (ou não) para o cemitério. Devolve a zona da Aura buscada, se ela ficou
/// presa ao Mage, e a zona do Mage.
fn auratouched_mage(leaves: bool) -> (Zone, bool, Zone) {
    use engine::game::game_object::AttachTarget;
    use engine::types::ability::{TargetFilter, TypedFilter};
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let mage = s
        .add_creature_to_hand_from_oracle(P0, "Auratouched Mage", 3, 3, AURATOUCHED_MAGE)
        .with_mana_cost(free())
        .id();
    let aura = s
        .add_spell_to_library_top(P0, "Asa", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .with_keyword(Keyword::Enchant(TargetFilter::Typed(
            TypedFilter::creature(),
        )))
        .id();
    for i in 0..3 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    let mut runner = s.build();
    assert!(try_cast(&mut runner, mage), "conjura o Mage");
    for _ in 0..10 {
        if runner.state().stack.len() == 1
            && runner.state().objects[&mage].zone == Zone::Battlefield
        {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    assert_eq!(
        runner.state().stack.len(),
        1,
        "o gatilho de entrada está na pilha"
    );
    if leaves {
        let st = runner.state_mut();
        let mut events = Vec::new();
        engine::game::zones::move_to_zone(st, mage, Zone::Graveyard, &mut events);
    }
    for _ in 0..4 {
        if !matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    // CR 701.23a: the search offers the Aura; pick it.
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::SearchChoice { ref cards, .. } if cards == &vec![aura]),
        "{:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::SelectCards { cards: vec![aura] })
        .expect("escolhe a Aura");
    resolve_stack(&mut runner);
    let st = runner.state();
    (
        st.objects[&aura].zone,
        st.objects[&aura].attached_to == Some(AttachTarget::Object(mage)),
        st.objects[&mage].zone,
    )
}

/// CR 303.4f + CR 608.2c: com o Mage no campo, a Aura buscada entra presa a
/// ele.
#[test]
fn auratouched_mage_attaches_the_found_aura_while_it_stays() {
    assert_eq!(
        auratouched_mage(false),
        (Zone::Battlefield, true, Zone::Battlefield)
    );
}

/// CR 400.7 + CR 608.2c: o Mage saiu do campo antes da resolução, então ele
/// não está "ainda" no campo; a Aura vai para a mão.
#[test]
fn auratouched_mage_sends_the_aura_to_hand_once_it_left() {
    assert_eq!(auratouched_mage(true), (Zone::Hand, false, Zone::Graveyard));
}

const FEATHER: &str = "Flying, lifelink\nWhenever you cast a noncreature spell that targets only Feather, you may choose any number of other creatures that spell could target and pay {2} for each of those creatures. If you do, for each of those creatures, copy that spell. The copy targets that creature. (Copies of permanent spells become tokens.)";

/// Feather, a creature of each player, and a free Giant Growth that targets
/// Feather, with five mana in the pool for the trigger's payment. `choose_both` picks both (elf, ogre) rather than the elf alone;
/// `accept` answers the "you may". Returns the powers of (Feather, elf, ogre,
/// bystander) and the mana left.
fn feather(accept: bool, choose_both: bool) -> ([i32; 4], u32) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let feather = s
        .add_creature_from_oracle(P0, "Feather, Radiant Arbiter", 3, 4, FEATHER)
        .id();
    let elf = s.add_creature(P0, "Elfo", 1, 1).id();
    let bystander = s.add_creature(P0, "Passante", 1, 1).id();
    let ogre = s.add_creature(P1, "Ogro", 2, 2).id();
    let growth = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Giant Growth",
            true,
            "Target creature gets +3/+3 until end of turn.",
        )
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Green; 5]);
    runner.cast(growth).target_object(feather).commit();
    let mut chose = false;
    for _ in 0..60 {
        let wf = runner.state().waiting_for.clone();
        match wf {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("decide o \"may\"");
            }
            WaitingFor::ChooseObjectsSelection { eligible, .. } => {
                // CR 115.1 + CR 707.10d: only creatures the spell could target,
                // other than Feather, are offered.
                assert!(
                    !eligible.contains(&TargetRef::Object(feather)),
                    "{eligible:?}"
                );
                let picked = if choose_both {
                    vec![elf, ogre]
                } else {
                    vec![elf]
                };
                chose = true;
                runner
                    .act(GameAction::SelectTargets {
                        targets: picked.into_iter().map(TargetRef::Object).collect(),
                    })
                    .expect("escolhe as criaturas");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("há uma ação legal");
                runner.act(action).expect("responde");
            }
        }
    }
    assert_eq!(chose, accept, "the choice is offered exactly when accepted");
    let st = runner.state();
    let power = |id: ObjectId| st.objects[&id].power.expect("power");
    (
        [power(feather), power(elf), power(ogre), power(bystander)],
        st.players[0].mana_pool.total() as u32,
    )
}

/// CR 707.10d + CR 608.2c: Feather copia a mágica uma vez para cada criatura
/// escolhida, e cada cópia mira a sua criatura; paga {2} por criatura.
#[test]
fn feather_copies_the_spell_onto_each_chosen_creature() {
    assert_eq!(feather(true, true), ([6, 4, 5, 1], 1));
    assert_eq!(feather(true, false), ([6, 4, 2, 1], 3));
}

/// Controle: recusando o "may", nada é escolhido, pago ou copiado.
#[test]
fn feather_declined_copies_nothing() {
    assert_eq!(feather(false, true), ([6, 1, 2, 1], 5));
}

const RANAR: &str = "Flying, vigilance\nThe first card you foretell each turn costs {0} to foretell.\nWhenever one or more cards are put into exile from your hand or a spell or ability you control exiles one or more permanents from the battlefield, create a 1/1 white Spirit creature token with flying.";

/// Foretells two cards in a row with {2} in the pool and Ranar on the
/// battlefield. Returns the mana left after each foretell.
fn ranar_foretells() -> (u32, u32) {
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Ranar the Ever-Watchful", 2, 3, RANAR);
    let cards: Vec<ObjectId> = (0..2)
        .map(|i| {
            s.add_spell_to_hand_from_oracle(P0, &format!("Presságio {i}"), false, "Draw a card.")
                .with_keyword(Keyword::Foretell(ManaCost::generic(1)))
                .id()
        })
        .collect();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Colorless; 2]);
    let mut left = Vec::new();
    for &card in &cards {
        let card_id = runner.state().objects[&card].card_id;
        runner
            .act(GameAction::Foretell {
                object_id: card,
                card_id,
            })
            .expect("pré-diz a carta");
        assert_eq!(runner.state().objects[&card].zone, Zone::Exile);
        left.push(runner.state().players[0].mana_pool.total() as u32);
    }
    (left[0], left[1])
}

/// CR 116.2h + CR 702.143a: com Ranar, a primeira carta pré-dita no turno não
/// custa nada; a segunda paga os {2} normais.
#[test]
fn ranar_makes_only_the_first_foretell_each_turn_free() {
    assert_eq!(ranar_foretells(), (2, 0));
}

/// Controle: sem Ranar, a primeira pré-dição já paga {2}.
#[test]
fn foretell_without_ranar_pays_two() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let card = s
        .add_spell_to_hand_from_oracle(P0, "Presságio", false, "Draw a card.")
        .with_keyword(engine::types::keywords::Keyword::Foretell(
            ManaCost::generic(1),
        ))
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, 0, &[ManaType::Colorless; 2]);
    let card_id = runner.state().objects[&card].card_id;
    runner
        .act(GameAction::Foretell {
            object_id: card,
            card_id,
        })
        .expect("pré-diz a carta");
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
}

const IMPACT_RESONANCE: &str = "Impact Resonance deals X damage divided as you choose among any number of target creatures, where X is the greatest amount of damage dealt by a source to a permanent or player this turn.";

/// A primeira fonte causa 2 a P1, à Muralha e ao Alvo (6 no total, 2 por
/// receptor); a segunda causa 3 a P1 (P1 recebe 5 no total). Impact Resonance
/// então mira só o Alvo. Devolve o dano que ela marcou no Alvo.
fn impact_resonance_damage() -> u32 {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature(P1, "Muralha", 0, 10);
    let goal = s.add_creature(P1, "Alvo", 0, 10).id();
    let quake = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Tremor",
            false,
            "Tremor deals 2 damage to each creature and each opponent.",
        )
        .with_mana_cost(free())
        .id();
    let jolt = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Choque",
            false,
            "Choque deals 3 damage to target player.",
        )
        .with_mana_cost(free())
        .id();
    let impact = s
        .add_spell_to_hand_from_oracle(P0, "Impact Resonance", true, IMPACT_RESONANCE)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner.cast(quake).resolve();
    runner.cast(jolt).target_player(P1).resolve();
    assert_eq!(runner.state().players[1].life, 15, "P1 levou 2 + 3");
    let before = runner.state().objects[&goal].damage_marked;
    runner
        .cast(impact)
        .target_object(goal)
        .distribute_among(&[(engine::types::ability::TargetRef::Object(goal), 3)])
        .resolve();
    runner.state().objects[&goal].damage_marked - before
}

/// CR 120.1 + CR 608.2i: X é o maior total de uma fonte a um receptor (3), não
/// o total por fonte (6), nem por receptor (5), nem a soma (9).
#[test]
fn impact_resonance_counts_the_largest_single_source_to_single_recipient() {
    assert_eq!(impact_resonance_damage(), 3);
}

const LABORATORY_DRUDGE: &str = "At the beginning of each end step, draw a card if you've cast a spell from a graveyard or activated an ability of a card in a graveyard this turn.";

/// Laboratory Drudge em campo; com `activate`, P0 ativa a habilidade de uma
/// carta no cemitério cujo custo a exila de lá. Devolve quantas cartas P0
/// comprou na etapa final.
fn laboratory_drudge_draws(activate: bool) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.add_creature_from_oracle(P0, "Laboratory Drudge", 1, 3, LABORATORY_DRUDGE);
    let relic = s
        .add_creature_to_graveyard(P0, "Relíquia", 1, 1)
        .from_oracle_text("{0}, Exile this card from your graveyard: You gain 1 life.")
        .id();
    let mut runner = s.build();
    if activate {
        runner.activate(relic, 0).resolve();
        assert_eq!(runner.state().objects[&relic].zone, Zone::Exile);
    }
    let hand_before = runner.state().players[0].hand.len();
    runner.advance_to_end_step();
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
            && st.phase == Phase::End
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        if runner.act(action).is_err() {
            break;
        }
    }
    runner.state().players[0].hand.len() - hand_before
}

/// CR 602.2 + CR 603.4: a ativação anunciada do cemitério conta, mesmo com o
/// custo tendo exilado a carta.
#[test]
fn laboratory_drudge_draws_after_a_graveyard_activation() {
    assert_eq!(laboratory_drudge_draws(true), 1);
}

/// Controle: sem conjurar nem ativar do cemitério, não compra.
#[test]
fn laboratory_drudge_draws_nothing_on_a_quiet_turn() {
    assert_eq!(laboratory_drudge_draws(false), 0);
}

const PENDANT_OF_PROSPERITY: &str = "This artifact enters under the control of an opponent of your choice.\n{2}, {T}: Draw a card, then you may put a land card from your hand onto the battlefield. This artifact's owner draws a card, then that player may put a land card from their hand onto the battlefield.";

/// Pendant of Prosperity de dono P1 sob o controle de P0. P0 ativa; cada
/// jogador tem um terreno na mão e aceita (ou recusa, com `accept` falso)
/// cada "may put". Devolve, por jogador, (cartas compradas, terrenos que
/// entraram sob o seu controle).
fn pendant_of_prosperity(accept: bool) -> [(usize, usize); 2] {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["C0"]);
    s.with_library_top(P1, &["C1"]);
    let land0 = s.add_land_to_hand(P0, "Terra0").id();
    let land1 = s.add_land_to_hand(P1, "Terra1").id();
    let pendant = s
        .add_artifact_from_oracle(P1, "Pendant of Prosperity", PENDANT_OF_PROSPERITY)
        .id();
    let mut runner = s.build();
    {
        let obj = runner
            .state_mut()
            .objects
            .get_mut(&pendant)
            .expect("pendant");
        obj.base_controller = Some(P0);
        obj.controller = P0;
    }
    give_mana(&mut runner, 0, &[ManaType::Colorless, ManaType::Colorless]);
    let hands = [hand_size(&runner, P0), hand_size(&runner, P1)];
    let _ = runner.activate(pendant, 0).stop_at_optional().try_resolve();
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let legal = engine::ai_support::legal_actions(st);
                legal
                    .iter()
                    .find(|a| match a {
                        GameAction::SelectCards { cards } => {
                            cards.contains(&land0) || cards.contains(&land1)
                        }
                        GameAction::ChooseTarget {
                            target: Some(engine::types::ability::TargetRef::Object(id)),
                        } => *id == land0 || *id == land1,
                        _ => false,
                    })
                    .or_else(|| legal.first())
                    .cloned()
                    .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for))
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let lands_of = |p: PlayerId| {
        [land0, land1]
            .iter()
            .filter(|id| st.objects[id].zone == Zone::Battlefield && st.objects[id].controller == p)
            .count()
    };
    [
        (
            hand_size(&runner, P0) + lands_of(P0) - hands[0],
            lands_of(P0),
        ),
        (
            hand_size(&runner, P1) + lands_of(P1) - hands[1],
            lands_of(P1),
        ),
    ]
}

/// CR 108.3 + CR 109.5: quem ativa (P0) compra e põe o próprio terreno; o
/// dono do Pendant (P1) compra e põe o terreno da mão DELE, não o de P0.
#[test]
fn pendant_of_prosperity_owner_draws_and_puts_their_land() {
    assert_eq!(pendant_of_prosperity(true), [(1, 1), (1, 1)]);
}

/// Controle: recusando os dois "may", cada um só compra.
#[test]
fn pendant_of_prosperity_declined_puts_only_draw() {
    assert_eq!(pendant_of_prosperity(false), [(1, 0), (1, 0)]);
}

// ---------------------------------------------------------------------------
// Boreas Charger — "When this creature leaves the battlefield, choose an
// opponent who controls more lands than you. Search your library for a number
// of Plains cards equal to the difference, reveal those cards, put one of them
// onto the battlefield tapped and the rest into your hand, then shuffle."
// ---------------------------------------------------------------------------

const BOREAS_CHARGER: &str = "Flying\nWhen this creature leaves the battlefield, choose an opponent who controls more lands than you. Search your library for a number of Plains cards equal to the difference, reveal those cards, put one of them onto the battlefield tapped and the rest into your hand, then shuffle.";

/// P0 controls two lands and P1 controls `opponent_lands`; the Charger is
/// destroyed. Returns how many of the five Plains in P0's library end on the
/// battlefield tapped and in P0's hand.
fn boreas_charger(opponent_lands: usize) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let charger = s
        .add_creature_from_oracle(P0, "Boreas Charger", 2, 1, BOREAS_CHARGER)
        .id();
    for i in 0..2 {
        s.add_land(P0, &format!("Terreno {i}"));
    }
    for i in 0..opponent_lands {
        s.add_land(P1, &format!("Terreno do oponente {i}"));
    }
    let kill = s
        .add_spell_to_hand(P0, "Destruir", true)
        .with_mana_cost(free())
        .from_oracle_text("Destroy target creature.")
        .id();
    s.add_card_to_library_top(P0, "Fundo");
    let plains: Vec<ObjectId> = (0..5)
        .map(|i| {
            s.add_land_to_library_top(P0, &format!("Planície {i}"))
                .with_subtypes(vec!["Plains"])
                .id()
        })
        .collect();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, kill), "conjura o Destruir");
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::NamedChoice { options, .. } => {
                runner
                    .act(GameAction::ChooseOption {
                        choice: options.first().cloned().expect("há um oponente"),
                    })
                    .expect("escolhe o oponente");
            }
            WaitingFor::SearchChoice { cards, count, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: cards.into_iter().take(count).collect(),
                    })
                    .expect("acha as Planícies");
            }
            WaitingFor::SearchPartitionChoice {
                cards,
                primary_count,
                ..
            } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: cards.into_iter().take(primary_count as usize).collect(),
                    })
                    .expect("escolhe a do campo");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&charger].zone, Zone::Graveyard);
    let state = runner.state();
    let on_battlefield = plains
        .iter()
        .filter(|id| state.objects[id].zone == Zone::Battlefield && state.objects[id].tapped)
        .count();
    let in_hand = plains
        .iter()
        .filter(|id| state.objects[id].zone == Zone::Hand)
        .count();
    (on_battlefield, in_hand)
}

/// CR 608.2c + CR 701.23a: with five lands against P0's two, the difference is
/// three — one Plains enters tapped and two go to hand.
#[test]
fn boreas_charger_searches_for_the_land_difference() {
    assert_eq!(boreas_charger(5), (1, 2));
}

/// CR 608.2d: with no opponent controlling more lands, no opponent can be
/// chosen and nothing is searched for.
#[test]
fn boreas_charger_without_a_land_rich_opponent_searches_nothing() {
    assert_eq!(boreas_charger(1), (0, 0));
}

// ---------------------------------------------------------------------------
// Isperia the Inscrutable — "Whenever Isperia deals combat damage to a player,
// choose a card name. That player reveals their hand. If a card with the chosen
// name is revealed this way, search your library for a creature card with
// flying, reveal it, put it into your hand, then shuffle."
// ---------------------------------------------------------------------------

const ISPERIA: &str = "Flying\nWhenever Isperia deals combat damage to a player, choose a card name. That player reveals their hand. If a card with the chosen name is revealed this way, search your library for a creature card with flying, reveal it, put it into your hand, then shuffle.";

/// Isperia attacks P1 unblocked and P0 names `named`; P1's hand holds "Pedra"
/// and "Joia". Returns the zone of the flying creature in P0's library and
/// whether a library was shuffled.
fn isperia(named: &str) -> (Zone, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for name in ["Pedra", "Joia"] {
        s.add_card_to_hand(P1, name);
    }
    let isperia = s
        .add_creature_from_oracle(P0, "Isperia the Inscrutable", 3, 6, ISPERIA)
        .id();
    s.add_card_to_library_top(P0, "Fundo");
    let flier = s
        .add_creature_to_library_top(P0, "Ave", 1, 1)
        .with_keyword(engine::types::keywords::Keyword::Flying)
        .id();
    s.add_card_to_library_top(P0, "Topo");
    let mut runner = s.build();
    runner.state_mut().all_card_names = vec![
        "Pedra".to_string(),
        "Joia".to_string(),
        "Ausente".to_string(),
    ]
    .into();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(isperia, engine::game::combat::AttackTarget::Player(P1))])
        .expect("ataca");
    let mut shuffled = false;
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain && st.stack.is_empty() {
            break;
        }
        let action = match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueio");
                continue;
            }
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: named.to_string(),
            },
            WaitingFor::SearchChoice { cards, count, .. } => GameAction::SelectCards {
                cards: cards.into_iter().take(count).collect(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("pergunta inesperada: {other:?}"),
        };
        let result = runner.act(action).expect("ação aceita");
        shuffled |= result.events.iter().any(|event| {
            matches!(
                event,
                engine::types::events::GameEvent::EffectResolved {
                    kind: engine::types::ability::EffectKind::Shuffle,
                    ..
                }
            )
        });
    }
    (runner.state().objects[&flier].zone, shuffled)
}

/// CR 701.20a + CR 701.23a + CR 608.2c: naming a card in P1's hand lets P0
/// fetch the flier and shuffle afterwards.
#[test]
fn isperia_naming_a_card_in_hand_searches_for_a_flier() {
    assert_eq!(isperia("Joia"), (Zone::Hand, true));
}

/// CR 608.2c: naming a card P1 doesn't hold finds nothing to gate on, so P0
/// doesn't search.
#[test]
fn isperia_naming_a_missing_card_does_not_search() {
    assert_eq!(isperia("Ausente"), (Zone::Library, false));
}

// ---------------------------------------------------------------------------
// "<permanent> an opponent controls becomes tapped" vs "you tap an untapped
// creature an opponent controls" (Gideon's Avenger, Lifetap, Verity Circle /
// Hylda of the Icy Crown).
// ---------------------------------------------------------------------------

/// P0 controls a watcher with `watcher`; P1 taps its own creature with its
/// `{T}` ability. Returns P0's life afterwards (each trigger gains 1).
fn opponent_taps_own_creature(watcher: &str) -> i32 {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_artifact_from_oracle(P0, "Vigia", watcher);
    let tapper = s
        .add_creature_from_oracle(P1, "Batedor", 1, 1, "{T}: Draw a card.")
        .id();
    s.with_library_top(P1, &["B1", "B2"]);
    let mut runner = s.build();
    let start = runner.state().players[0].life;
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    runner.activate(tapper, 0).resolve();
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    assert!(runner.state().objects[&tapper].tapped, "o Batedor virou");
    runner.state().players[0].life - start
}

/// CR 701.26a: "becomes tapped" names no tapper, so an opponent tapping their
/// own creature triggers it.
#[test]
fn opponent_creature_becoming_tapped_by_its_controller_triggers() {
    assert_eq!(
        opponent_taps_own_creature(
            "Whenever a creature an opponent controls becomes tapped, you gain 1 life."
        ),
        1
    );
}

/// CR 701.26a + CR 109.5: "you tap" needs a tap you caused; the opponent
/// tapping their own creature does not trigger it.
#[test]
fn you_tap_an_opponent_creature_ignores_the_opponents_own_tap() {
    assert_eq!(
        opponent_taps_own_creature(
            "Whenever you tap an untapped creature an opponent controls, you gain 1 life."
        ),
        0
    );
}

/// CR 701.26a: "you tap" still triggers when your spell taps it.
#[test]
fn you_tap_an_opponent_creature_with_your_spell_triggers() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_artifact_from_oracle(
        P0,
        "Vigia",
        "Whenever you tap an untapped creature an opponent controls, you gain 1 life.",
    );
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    let frost = s
        .add_spell_to_hand(P0, "Sopro Gelado", true)
        .with_mana_cost(free())
        .from_oracle_text("Tap target creature.")
        .id();
    let mut runner = s.build();
    let start = runner.state().players[0].life;
    assert!(try_cast(&mut runner, frost), "conjura");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    assert!(runner.state().objects[&bear].tapped);
    assert_eq!(runner.state().players[0].life - start, 1);
}

// ---------------------------------------------------------------------------
// Verity Circle / Rhoda, Geist Avenger: "Whenever a creature an opponent
// controls becomes tapped, if it isn't being declared as an attacker, ..."
// ---------------------------------------------------------------------------

const NOT_DECLARED_WATCHER: &str = "Whenever a creature an opponent controls becomes tapped, if it isn't being declared as an attacker, you gain 1 life.";

/// CR 508.1f + CR 603.4: the tap of declaring the attacker does not trigger it.
#[test]
fn becomes_tapped_skips_the_attack_declaration_tap() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_artifact_from_oracle(P1, "Vigia", NOT_DECLARED_WATCHER);
    let attacker = s.add_creature(P0, "Atacante", 2, 2).id();
    let mut runner = s.build();
    let start = runner.state().players[1].life;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declara");
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => break,
        }
    }
    assert!(runner.state().objects[&attacker].tapped, "atacou virado");
    assert_eq!(runner.state().players[1].life, start, "não disparou");
}

/// CR 508.1f + CR 603.4: any other tap still triggers it.
#[test]
fn becomes_tapped_not_declared_still_triggers_on_other_taps() {
    assert_eq!(opponent_taps_own_creature(NOT_DECLARED_WATCHER), 1);
}

// ---------------------------------------------------------------------------
// Ramses, Assassin Lord: "Whenever a player loses the game, if they were
// attacked this turn by an Assassin you controlled, you win the game."
// ---------------------------------------------------------------------------

const RAMSES: &str = "Whenever a player loses the game, if they were attacked this turn by an Assassin you controlled, you win the game.";

/// Three players. P0 controls Ramses and attacks `attacked` with a creature of
/// `attacker_subtype`; then P1 concedes (CR 104.3a: it loses the game). Returns
/// the winner, if the game ended.
fn ramses_after_attack(
    attacker_subtype: &str,
    attacked: engine::types::player::PlayerId,
) -> Option<engine::types::player::PlayerId> {
    let mut s = GameScenario::new_n_player(3, 20);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Ramses", 1, 1, RAMSES)
        .with_subtypes(vec!["Human", "Assassin"]);
    let attacker = s
        .add_creature(P0, "Atacante", 1, 1)
        .with_subtypes(vec![attacker_subtype])
        .id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(
            attacker,
            engine::game::combat::AttackTarget::Player(attacked),
        )])
        .expect("declara");
    runner
        .act(GameAction::Concede { player_id: P1 })
        .expect("P1 desiste");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => break,
        }
    }
    match &runner.state().waiting_for {
        WaitingFor::GameOver { winner } => *winner,
        _ => None,
    }
}

/// CR 508.6 + CR 104.2a: P1 was attacked by P0's Assassin this turn and lost,
/// so P0 wins although P2 is still in the game.
#[test]
fn ramses_wins_when_an_assassin_attacked_the_loser() {
    assert_eq!(ramses_after_attack("Assassin", P1), Some(P0));
}

/// A non-Assassin attacker does not satisfy the condition.
#[test]
fn ramses_needs_an_assassin_attacker() {
    assert_eq!(ramses_after_attack("Soldier", P1), None);
}

/// CR 508.6: the Assassin attacked P2, not the player who lost.
#[test]
fn ramses_needs_the_loser_to_have_been_attacked() {
    assert_eq!(
        ramses_after_attack("Assassin", engine::types::player::PlayerId(2)),
        None
    );
}

// ---------------------------------------------------------------------------
// Ib Halfheart, Goblin Tactician: "Whenever another Goblin you control becomes
// blocked, sacrifice it. If you do, it deals 4 damage to each creature
// blocking it."
// ---------------------------------------------------------------------------

/// CR 608.2h + CR 509.1h: the Goblin is sacrificed first; it then deals 4
/// damage, as it last existed, to each creature that was blocking it.
#[test]
fn ib_halfheart_sacrificed_goblin_damages_its_blockers() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(
        P0,
        "Ib Halfheart, Goblin Tactician",
        3,
        2,
        "Whenever another Goblin you control becomes blocked, sacrifice it. If you do, it deals 4 damage to each creature blocking it.",
    )
    .with_subtypes(vec!["Goblin", "Advisor"]);
    let goblin = s
        .add_creature(P0, "Goblin", 1, 1)
        .with_subtypes(vec!["Goblin"])
        .id();
    let wall_a = s.add_creature(P1, "Muro A", 0, 4).id();
    let wall_b = s.add_creature(P1, "Muro B", 0, 5).id();
    let bystander = s.add_creature(P1, "Espectador", 0, 4).id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(goblin, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declara");
    for _ in 0..10 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    runner
        .act(GameAction::DeclareBlockers {
            assignments: vec![(wall_a, goblin), (wall_b, goblin)],
        })
        .expect("bloqueia");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => break,
        }
    }
    let zone = |id| runner.state().objects[&id].zone;
    assert_eq!(zone(goblin), Zone::Graveyard, "o Goblin foi sacrificado");
    assert_eq!(zone(wall_a), Zone::Graveyard, "Muro A levou 4");
    assert_eq!(
        runner.state().objects[&wall_b].damage_marked,
        4,
        "Muro B levou 4"
    );
    assert_eq!(runner.state().objects[&bystander].damage_marked, 0);
}

// ---------------------------------------------------------------------------
// Reyhan, Last of the Abzan: "Whenever a creature you control dies or is put
// into the command zone, if it had one or more +1/+1 counters on it, you may
// put that many +1/+1 counters on target creature."
// CR 903.9b: a commander that would go to its owner's hand may go to the
// command zone instead; that move from the battlefield is the "put into the
// command zone" half of the trigger.
// ---------------------------------------------------------------------------

const REYHAN: &str = "Reyhan enters with three +1/+1 counters on it.\nWhenever a creature you control dies or is put into the command zone, if it had one or more +1/+1 counters on it, you may put that many +1/+1 counters on target creature.";

/// P0 controls Reyhan, a 2/2 commander with two +1/+1 counters and a bystander.
/// P0 casts "Return target creature to its owner's hand." at the commander and
/// answers the CR 903.9b question with `index`. Returns the +1/+1 counters on the
/// bystander once everything has resolved, and the commander's zone.
fn reyhan_after_bounce(index: usize) -> (u32, Zone) {
    use engine::types::ability::TargetRef;
    use engine::types::counter::CounterType;
    use engine::types::format::FormatConfig;

    let mut scenario = GameScenario::new_with_format(FormatConfig::commander(), 2, 42);
    scenario.at_phase(Phase::PreCombatMain);
    // Printed 0/0; the scenario places it without its entry counters, so give
    // it a surviving base.
    scenario.add_creature_from_oracle(P0, "Reyhan", 1, 1, REYHAN);
    let commander = scenario
        .add_creature(P0, "Counter Commander", 2, 2)
        .with_plus_counters(2)
        .commander()
        .id();
    let receiver = scenario.add_creature(P0, "Receiver", 2, 2).id();
    let bounce = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Bounce",
            true,
            "Return target creature to its owner's hand.",
        )
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();

    runner.cast(bounce).target_object(commander).resolve();
    let mut guard = 0;
    loop {
        guard += 1;
        assert!(guard < 40, "the bounce and its triggers did not finish");
        match runner.state().waiting_for.clone() {
            WaitingFor::ReplacementChoice { .. } => {
                runner
                    .act(GameAction::ChooseReplacement { index })
                    .expect("answer the commander replacement");
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(receiver)),
                    })
                    .expect("aim Reyhan's trigger at the receiver");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept Reyhan's trigger");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            _ => break,
        }
    }
    let on_receiver = runner.state().objects[&receiver]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (on_receiver, runner.state().objects[&commander].zone)
}

#[test]
fn reyhan_triggers_when_a_bounced_commander_goes_to_the_command_zone() {
    let (on_receiver, zone) = reyhan_after_bounce(0);
    assert_eq!(zone, Zone::Command, "index 0 takes the command-zone option");
    assert_eq!(
        on_receiver, 2,
        "Reyhan moves the two counters the commander had"
    );
}

#[test]
fn reyhan_ignores_a_commander_bounced_to_its_owners_hand() {
    let (on_receiver, zone) = reyhan_after_bounce(1);
    assert_eq!(zone, Zone::Hand, "index 1 declines the command-zone option");
    assert_eq!(
        on_receiver, 0,
        "a creature returned to hand neither dies nor goes to the command zone"
    );
}

// ---------------------------------------------------------------------------
// Aven Soulgazer / Smoke Teller: "{2}{W}: Look at target face-down creature."
// CR 701.20e: looking shows the card only to the specified player; CR 708.5
// otherwise keeps a face-down permanent hidden from everyone but its controller.
// ---------------------------------------------------------------------------

const AVEN_SOULGAZER: &str = "Flying\n{2}{W}: Look at target face-down creature.";

/// P1 manifests two cards; P0 controls Aven Soulgazer and looks at the first.
/// Returns the name each face-down creature shows to P0 afterwards.
fn soulgazer_names_seen_by_looker() -> (String, String) {
    use engine::game::morph::manifest_card;
    use engine::game::visibility::filter_state_for_viewer;
    use engine::types::ability::FaceDownProfile;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let soulgazer = scenario
        .add_creature_from_oracle(P0, "Aven Soulgazer", 2, 2, AVEN_SOULGAZER)
        .id();
    let looked = scenario.add_card_to_library_top(P1, "Hidden Grizzly");
    let unlooked = scenario.add_card_to_library_top(P1, "Hidden Wolf");
    let mut runner = scenario.build();
    let mut events = Vec::new();
    for card in [looked, unlooked] {
        manifest_card(
            runner.state_mut(),
            P1,
            card,
            card,
            FaceDownProfile::vanilla_2_2(),
            None,
            &mut events,
        )
        .expect("manifest");
    }
    let before = filter_state_for_viewer(runner.state(), P0);
    assert_eq!(
        before.objects[&looked].name,
        engine::game::visibility::HIDDEN_CARD_NAME,
        "CR 708.5: P0 can't see P1's face-down creature before looking"
    );

    give_mana(
        &mut runner,
        0,
        &[ManaType::White, ManaType::White, ManaType::White],
    );
    let index = runner.state().objects[&soulgazer]
        .abilities
        .iter()
        .position(|a| a.cost.is_some())
        .expect("the look ability");
    runner
        .activate(soulgazer, index)
        .target_object(looked)
        .resolve();

    let after = filter_state_for_viewer(runner.state(), P0);
    let controller_view = filter_state_for_viewer(runner.state(), P1);
    assert_eq!(controller_view.objects[&looked].name, "Hidden Grizzly");
    assert!(
        runner.state().objects[&looked].face_down,
        "looking doesn't turn it face up"
    );
    (
        after.objects[&looked].name.clone(),
        after.objects[&unlooked].name.clone(),
    )
}

#[test]
fn soulgazer_shows_the_looked_at_face_down_creature_to_its_controller() {
    let (looked, _) = soulgazer_names_seen_by_looker();
    assert_eq!(looked, "Hidden Grizzly");
}

#[test]
fn soulgazer_leaves_other_face_down_creatures_hidden() {
    let (_, unlooked) = soulgazer_names_seen_by_looker();
    assert_eq!(unlooked, engine::game::visibility::HIDDEN_CARD_NAME);
}

// ---------------------------------------------------------------------------
// Rose Room Treasurer: a Treasure on the first and second resolutions this
// turn; otherwise an optional {X} payment whose reflexive deals X damage.
// CR 608.2c: "this is the first or second time" reads how many times this
// ability resolved this turn. CR 603.12: the reflexive follows the payment.
// ---------------------------------------------------------------------------

const ROSE_ROOM_TREASURER: &str = "Alliance — Whenever another creature you control enters, create a Treasure token if this is the first or second time this ability has resolved this turn. Otherwise, you may pay {X}. When you do, this creature deals X damage to any target.";

/// Casts `entries` free creatures with Rose Room Treasurer out, paying X = 2
/// whenever the payment is offered and aiming the damage at P1. Returns
/// (Treasures created, P1's life lost, damage prompts seen).
fn rose_room_treasurer_after(entries: usize) -> (usize, i32, usize) {
    use engine::types::ability::TargetRef;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Rose Room Treasurer", 3, 3, ROSE_ROOM_TREASURER);
    let creatures: Vec<_> = (0..entries)
        .map(|i| {
            scenario
                .add_creature_to_hand(P0, &format!("Ally {i}"), 1, 1)
                .with_mana_cost(free())
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    let life_before = runner.state().players[1].life;
    let mut prompts = 0;
    for creature in creatures {
        let card_id = runner.state().objects[&creature].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: creature,
                card_id,
                targets: Vec::new(),
                payment_mode: Default::default(),
            })
            .expect("cast the free creature");
        let mut guard = 0;
        loop {
            guard += 1;
            assert!(guard < 40, "the entry trigger did not finish");
            match runner.state().waiting_for.clone() {
                WaitingFor::OptionalEffectChoice { .. } => {
                    give_mana(&mut runner, 0, &[ManaType::Colorless, ManaType::Colorless]);
                    runner
                        .act(GameAction::DecideOptionalEffect { accept: true })
                        .expect("accept the payment");
                }
                WaitingFor::PayAmountChoice { .. } => {
                    runner
                        .act(GameAction::SubmitPayAmount { amount: 2 })
                        .expect("pay X = 2");
                }
                WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                    prompts += 1;
                    runner
                        .act(GameAction::ChooseTarget {
                            target: Some(TargetRef::Player(P1)),
                        })
                        .expect("aim the damage at P1");
                }
                WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                    runner.act(GameAction::PassPriority).expect("pass priority");
                }
                _ => break,
            }
        }
    }
    let treasures = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[id].name == "Treasure")
        .count();
    (
        treasures,
        life_before - runner.state().players[1].life,
        prompts,
    )
}

#[test]
fn rose_room_treasurer_makes_treasures_on_its_first_two_resolutions() {
    assert_eq!(rose_room_treasurer_after(2), (2, 0, 0));
}

#[test]
fn rose_room_treasurer_third_resolution_pays_x_to_deal_damage() {
    assert_eq!(rose_room_treasurer_after(3), (2, 2, 1));
}

// ---------------------------------------------------------------------------
// Azra Oddsmaker: discard a card to choose a creature; when that creature
// deals combat damage to a player this turn, draw two cards. CR 603.7: the
// delayed trigger watches the chosen creature.
// ---------------------------------------------------------------------------

const AZRA_ODDSMAKER: &str = "At the beginning of combat on your turn, you may discard a card. If you do, choose a creature. Whenever that creature deals combat damage to a player this turn, you draw two cards.";

/// P0 chooses `chosen` at the beginning of combat, then attacks with the Bear
/// alone. Returns (cards drawn, whether the discard happened).
fn azra_oddsmaker(choose_bear: bool) -> (usize, bool) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["C1", "C2", "C3", "C4"]);
    s.add_creature_from_oracle(P0, "Azra Oddsmaker", 3, 3, AZRA_ODDSMAKER);
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let wolf = s.add_creature(P0, "Lobo", 3, 3).id();
    let fodder = s.add_card_to_hand(P0, "Descarte");
    let mut runner = s.build();
    let chosen = if choose_bear { bear } else { wolf };
    runner.advance_to_phase(Phase::BeginCombat);
    drive_preferring(&mut runner, chosen);
    let discarded = runner.state().objects[&fodder].zone == Zone::Graveyard;
    let library_before = runner.state().players[0].library.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("Urso ataca");
    runner.combat_damage();
    resolve_stack(&mut runner);
    (
        library_before - runner.state().players[0].library.len(),
        discarded,
    )
}

#[test]
fn azra_oddsmaker_draws_two_when_the_chosen_creature_connects() {
    assert_eq!(azra_oddsmaker(true), (2, true));
}

#[test]
fn azra_oddsmaker_ignores_damage_from_an_unchosen_creature() {
    assert_eq!(azra_oddsmaker(false), (0, true));
}

const ARADESH_THE_FOUNDER: &str = "Enlist (As this creature attacks, you may tap a nonattacking creature you control without summoning sickness. When you do, add its power to this creature's until end of turn.)\nWhenever a creature you control attacks, if it enlisted a creature this combat, the creature that attacked gains double strike until end of turn. If that creature's power is 4 or greater, draw a card.";
const LINEBREAKER_BALOTH: &str = "Enlist (As this creature attacks, you may tap a nonattacking creature you control without summoning sickness. When you do, add its power to this creature's until end of turn.)";

/// P0 controls Aradesh (1/4), Linebreaker Baloth (4/5) and Grizzly Bears (2/2),
/// each with its card-data keywords. `baloth_attacks` picks the attacker
/// (Baloth, or Aradesh itself); it enlists the Bears when `enlist`. Returns
/// (attacker has double strike, cards drawn).
fn aradesh_the_founder(baloth_attacks: bool, enlist: bool) -> (bool, usize) {
    use engine::game::combat::AttackTarget;
    use engine::game::keywords::has_keyword;
    use engine::types::keywords::Keyword;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["C1", "C2", "C3"]);
    let aradesh = s
        .add_creature(P0, "Aradesh, the Founder", 1, 4)
        .from_oracle_text_with_keywords(&["Enlist"], ARADESH_THE_FOUNDER)
        .id();
    let baloth = s
        .add_creature(P0, "Linebreaker Baloth", 4, 5)
        .from_oracle_text_with_keywords(&["Enlist"], LINEBREAKER_BALOTH)
        .id();
    let bears = s.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let attacker = if baloth_attacks { baloth } else { aradesh };
    let mut runner = s.build();
    let library_before = runner.state().players[0].library.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataque declarado");
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::EnlistChoice { attacker: a, .. } if a == attacker),
        "{:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::ChooseEnlist {
            target: enlist.then_some(bears),
        })
        .expect("escolha de alistamento");
    assert_eq!(runner.state().objects[&bears].tapped, enlist);
    resolve_stack(&mut runner);
    (
        has_keyword(&runner.state().objects[&attacker], &Keyword::DoubleStrike),
        library_before - runner.state().players[0].library.len(),
    )
}

#[test]
fn aradesh_the_founder_grants_double_strike_and_draws_for_a_strong_enlister() {
    // Baloth's power is 4 before (6 after) the enlist bonus: double strike and
    // a card, whichever of the two attack triggers resolves first.
    assert_eq!(aradesh_the_founder(true, true), (true, 1));
}

#[test]
fn aradesh_the_founder_grants_itself_double_strike_without_drawing_when_weak() {
    // Aradesh enlists the Bears: 1 + 2 = 3 power, double strike, no card.
    assert_eq!(aradesh_the_founder(false, true), (true, 0));
}

#[test]
fn aradesh_the_founder_ignores_an_attacker_that_did_not_enlist() {
    assert_eq!(aradesh_the_founder(true, false), (false, 0));
}

const SIGIL_CAPTAIN: &str = "Whenever a creature you control enters, if that creature is 1/1, put two +1/+1 counters on it.";

/// P0 controls Sigil Captain and casts a {0} creature: Memnite (1/1) when
/// `one_one`, otherwise Ornithopter (0/2, flying). Returns the +1/+1 counters
/// on the entered creature.
fn sigil_captain(one_one: bool) -> u32 {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Sigil Captain", 3, 3, SIGIL_CAPTAIN);
    let entrant = if one_one {
        s.add_creature_to_hand(P0, "Memnite", 1, 1)
            .with_mana_cost(free())
            .id()
    } else {
        s.add_creature_to_hand(P0, "Ornithopter", 0, 2)
            .with_mana_cost(free())
            .from_oracle_text_with_keywords(&["Flying"], "Flying")
            .id()
    };
    let mut runner = s.build();
    assert!(try_cast(&mut runner, entrant), "a criatura é conjurada");
    resolve_stack(&mut runner);
    let obj = &runner.state().objects[&entrant];
    assert_eq!(obj.zone, Zone::Battlefield);
    obj.counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn sigil_captain_grows_an_entering_one_one() {
    assert_eq!(sigil_captain(true), 2);
}

#[test]
fn sigil_captain_ignores_an_entering_creature_that_is_not_one_one() {
    assert_eq!(sigil_captain(false), 0);
}

const TAEKO_THE_PATIENT_AVALANCHE: &str = "Taeko enters tapped.\nWhenever another creature you control leaves the battlefield, if it didn't die, scry 1 and put a +1/+1 counter on Taeko.\nWhenever Taeko attacks, you may pay {U/B}. When you do, target attacking creature can't be blocked this turn.";

/// P0 controls Taeko and Grizzly Bears, then removes the Bears with Unsummon
/// (`bounce`) or Doom Blade. Returns the +1/+1 counters on Taeko and where the
/// Bears went.
fn taeko_the_patient_avalanche(bounce: bool) -> (u32, Zone) {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["C1", "C2"]);
    let taeko = s
        .add_creature(P0, "Taeko, the Patient Avalanche", 4, 5)
        .from_oracle_text_with_keywords(&["Scry"], TAEKO_THE_PATIENT_AVALANCHE)
        .id();
    let bears = s.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let spell = if bounce {
        s.add_spell_to_hand_from_oracle(
            P0,
            "Unsummon",
            true,
            "Return target creature to its owner's hand.",
        )
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        })
        .id()
    } else {
        s.add_spell_to_hand_from_oracle(P0, "Doom Blade", true, "Destroy target nonblack creature.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Black],
                generic: 1,
            })
            .id()
    };
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[ManaType::Blue, ManaType::Black, ManaType::Colorless],
    );
    let _ = runner.cast(spell).target_object(bears).commit();
    resolve_stack(&mut runner);
    (
        runner.state().objects[&taeko]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        runner.state().objects[&bears].zone,
    )
}

#[test]
fn taeko_grows_when_another_creature_leaves_without_dying() {
    assert_eq!(taeko_the_patient_avalanche(true), (1, Zone::Hand));
}

#[test]
fn taeko_ignores_a_creature_that_died() {
    assert_eq!(taeko_the_patient_avalanche(false), (0, Zone::Graveyard));
}

const PSYCHOGENIC_PROBE: &str = "Whenever a spell or ability causes a player to shuffle their library, this artifact deals 2 damage to that player.";
const CLEAR_THE_MIND: &str =
    "Target player shuffles their graveyard into their library.\nDraw a card.";

/// Three players. P0 controls Psychogenic Probe and casts Clear the Mind
/// targeting `target`, who shuffles. Returns each player's life total.
fn psychogenic_probe(target: PlayerId) -> [i32; 3] {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::PreCombatMain);
    for player in [P0, P1, PlayerId(2)] {
        s.with_library_top(player, &["L1", "L2", "L3"]);
    }
    s.add_artifact_from_oracle(P0, "Psychogenic Probe", PSYCHOGENIC_PROBE);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Clear the Mind", false, CLEAR_THE_MIND)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 2,
        })
        .id();
    let mut runner = s.build();
    give_mana(
        &mut runner,
        0,
        &[ManaType::Blue, ManaType::Colorless, ManaType::Colorless],
    );
    let _ = runner.cast(spell).target_player(target).commit();
    resolve_stack(&mut runner);
    let players = &runner.state().players;
    [players[0].life, players[1].life, players[2].life]
}

#[test]
fn psychogenic_probe_damages_the_opponent_who_shuffled() {
    assert_eq!(psychogenic_probe(P1), [20, 18, 20]);
}

#[test]
fn psychogenic_probe_damages_its_own_controller_when_they_shuffle() {
    assert_eq!(psychogenic_probe(P0), [18, 20, 20]);
}
