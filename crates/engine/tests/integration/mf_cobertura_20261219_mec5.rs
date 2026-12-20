//! Cobertura do motor, bloco mec5 (sessão manual de 19/12/2026): cartas que
//! ficaram bloqueadas nos blocos anteriores. Cada correção tem um teste que
//! joga a carta e um caso de controle. As rolagens usam o RNG semeado do jogo
//! e as expectativas são lidas dos eventos `DieRolled` / `DieRollIgnored`.
#![allow(dead_code, unused_imports)]

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{GameRng, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

/// Responde os prompts com a primeira ação legal e passa a prioridade até a
/// pilha esvaziar.
fn drive(runner: &mut GameRunner) -> Vec<GameEvent> {
    let mut events = Vec::new();
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::GameOver { .. }) {
            break;
        }
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            let result = runner
                .act(GameAction::PassPriority)
                .expect("passa a prioridade");
            events.extend(result.events);
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.first().cloned() else {
            break;
        };
        let result = runner.act(action).expect("responde o prompt");
        events.extend(result.events);
    }
    events
}

fn clear_sickness(runner: &mut GameRunner, id: ObjectId) {
    let turn = runner.state().turn_number;
    let obj = runner.state_mut().objects.get_mut(&id).unwrap();
    obj.summoning_sick = false;
    obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

// ---------------------------------------------------------------------------
// Iron Mastiff: "roll a d20 for each player being attacked and ignore all but
// the highest roll" (CR 706.6) seguido da tabela de resultados (CR 706.2).
// ---------------------------------------------------------------------------

const IRON_MASTIFF: &str = "Whenever this creature attacks, roll a d20 for each player being attacked and ignore all but the highest roll.\n1—9 | This creature deals damage equal to its power to you.\n10—19 | This creature deals damage equal to its power to defending player.\n20 | This creature deals damage equal to its power to each opponent.";

struct MastiffAttack {
    kept: Vec<u8>,
    ignored: Vec<u8>,
    life: Vec<i32>,
}

/// Iron Mastiff (4/4) ataca P1; com `players == 3`, outra criatura ataca P2,
/// então dois jogadores estão sendo atacados.
fn mastiff_attack(players: u8, seed: u64) -> MastiffAttack {
    let mut s = GameScenario::new_n_player(players, 7);
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    if players == 3 {
        s.with_library_top(P2, &["Swamp", "Swamp"]);
    }
    let mastiff = s
        .add_creature_from_oracle(P0, "Iron Mastiff", 4, 4, IRON_MASTIFF)
        .id();
    let other = s.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let mut runner = s.build();
    clear_sickness(&mut runner, mastiff);
    clear_sickness(&mut runner, other);
    runner.advance_to_combat();
    let mut attacks = vec![(mastiff, AttackTarget::Player(P1))];
    if players == 3 {
        attacks.push((other, AttackTarget::Player(P2)));
    }
    runner.state_mut().rng = GameRng::seed_from_u64(seed);
    runner
        .declare_attackers(&attacks)
        .expect("declara os ataques");
    let events = drive(&mut runner);
    let kept = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::DieRolled {
                sides: 20,
                result: Some(r),
                ..
            } => Some(*r),
            _ => None,
        })
        .collect();
    let ignored = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::DieRollIgnored {
                sides: 20, result, ..
            } => Some(*result),
            _ => None,
        })
        .collect();
    let life = (0..players).map(|p| life(&runner, PlayerId(p))).collect();
    MastiffAttack {
        kept,
        ignored,
        life,
    }
}

/// A vida esperada de cada jogador pela tabela, dado o resultado mantido.
fn expected_life(players: u8, kept: u8) -> Vec<i32> {
    let mut life = vec![20; players as usize];
    match kept {
        1..=9 => life[0] -= 4,
        10..=19 => life[1] -= 4,
        _ => life.iter_mut().skip(1).for_each(|l| *l -= 4),
    }
    life
}

/// CR 706.6: atacando dois jogadores, o Mastiff rola dois d20 e só a maior
/// rolagem fica; a tabela aplica esse resultado.
#[test]
fn iron_mastiff_keeps_only_the_highest_of_one_d20_per_attacked_player() {
    let mut low_and_high = false;
    for seed in 0..30 {
        let attack = mastiff_attack(3, seed);
        assert_eq!(attack.kept.len(), 1, "semente {seed}: um resultado mantido");
        assert_eq!(
            attack.ignored.len(),
            1,
            "semente {seed}: uma rolagem ignorada"
        );
        assert!(
            attack.ignored[0] <= attack.kept[0],
            "semente {seed}: a ignorada ({}) não passa da mantida ({})",
            attack.ignored[0],
            attack.kept[0]
        );
        assert_eq!(
            attack.life,
            expected_life(3, attack.kept[0]),
            "semente {seed}: tabela aplicada ao resultado {}",
            attack.kept[0]
        );
        if (1..=9).contains(&attack.kept[0]) || (10..=19).contains(&attack.kept[0]) {
            low_and_high = true;
        }
    }
    assert!(low_and_high, "alguma semente cai na tabela de 1 a 19");
}

/// Controle: atacando um só jogador, rola um d20 e nada é ignorado.
#[test]
fn iron_mastiff_rolls_a_single_d20_against_one_player() {
    let mut bands = [false; 2];
    for seed in 0..30 {
        let attack = mastiff_attack(2, seed);
        assert_eq!(attack.kept.len(), 1, "semente {seed}: um d20 rolado");
        assert!(attack.ignored.is_empty(), "semente {seed}: nada ignorado");
        assert_eq!(
            attack.life,
            expected_life(2, attack.kept[0]),
            "semente {seed}: tabela aplicada ao resultado {}",
            attack.kept[0]
        );
        bands[usize::from(attack.kept[0] >= 10)] = true;
    }
    assert!(bands[0] && bands[1], "as duas faixas da tabela aparecem");
}

// ---------------------------------------------------------------------------
// Stalking Leonin: "secretly choose an opponent" ao entrar (CR 607.2d: a
// escolha fica no Leonin) e "Reveal the player you chose: Exile target
// creature that's attacking you if it's controlled by the chosen player.
// Activate only once." (CR 602.1: o custo é só revelar; CR 608.2c: o exílio
// só acontece se o atacante for do jogador escolhido).
// ---------------------------------------------------------------------------

const STALKING_LEONIN: &str = "When this creature enters, secretly choose an opponent.\nReveal the player you chose: Exile target creature that's attacking you if it's controlled by the chosen player. Activate only once.";

fn free() -> engine::types::mana::ManaCost {
    engine::types::mana::ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

struct LeoninBoard {
    runner: GameRunner,
    leonin: ObjectId,
    chosen: PlayerId,
    attackers: [ObjectId; 2],
}

/// Três jogadores: P0 lança o Leonin e escolhe um oponente; P1 e P2 têm um
/// atacante cada.
fn leonin_board() -> LeoninBoard {
    let mut s = GameScenario::new_n_player(3, 11);
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    s.with_library_top(P2, &["Swamp", "Swamp"]);
    let leonin = s
        .add_creature_to_hand_from_oracle(P0, "Stalking Leonin", 3, 3, STALKING_LEONIN)
        .with_mana_cost(free())
        .id();
    let a1 = s.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let a2 = s.add_creature(P2, "Hill Giant", 3, 3).id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&leonin].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: leonin,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("lança Stalking Leonin");
    drive(&mut runner);
    let chosen = runner.state().objects[&leonin]
        .chosen_player()
        .expect("o oponente escolhido fica guardado no Leonin");
    assert_ne!(chosen, P0, "escolhe um oponente");
    for id in [a1, a2] {
        clear_sickness(&mut runner, id);
    }
    LeoninBoard {
        runner,
        leonin,
        chosen,
        attackers: [a1, a2],
    }
}

/// Passa o turno para `attacker_owner`, que ataca P0 com sua criatura; P0
/// ativa o Leonin mirando o atacante. Devolve se o atacante foi exilado.
fn leonin_answers_attack(board: &mut LeoninBoard, attacker_owner: PlayerId) -> bool {
    let attacker = board.attackers[attacker_owner.0 as usize - 1];
    let runner = &mut board.runner;
    {
        let state = runner.state_mut();
        state.active_player = attacker_owner;
        state.priority_player = attacker_owner;
        state.turn_number += 1;
        state.phase = Phase::PreCombatMain;
        state.waiting_for = WaitingFor::Priority {
            player: attacker_owner,
        };
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P0))])
        .expect("declara o ataque contra P0");
    // Depois dos ataques, a prioridade passa até P0 poder responder.
    for _ in 0..6 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0) {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("passa a prioridade");
    }
    runner
        .activate(board.leonin, 0)
        .target_object(attacker)
        .resolve();
    !runner.state().battlefield.contains(&attacker)
}

/// CR 608.2c: o atacante do jogador escolhido é exilado.
#[test]
fn stalking_leonin_exiles_an_attacker_controlled_by_the_chosen_player() {
    let mut board = leonin_board();
    let chosen = board.chosen;
    assert!(
        leonin_answers_attack(&mut board, chosen),
        "o atacante do jogador escolhido vai para o exílio"
    );
    let attacker = board.attackers[chosen.0 as usize - 1];
    assert_eq!(
        board.runner.state().objects[&attacker].zone,
        engine::types::zones::Zone::Exile
    );
}

/// Controle: mirando o atacante do outro oponente, nada acontece, e a
/// habilidade não pode ser ativada de novo (CR 602.1b, "Activate only once").
#[test]
fn stalking_leonin_spares_an_attacker_of_the_other_opponent_and_is_spent() {
    let mut board = leonin_board();
    let other = if board.chosen == P1 { P2 } else { P1 };
    assert!(
        !leonin_answers_attack(&mut board, other),
        "o atacante de quem não foi escolhido continua no campo"
    );
    let leonin = board.leonin;
    let again = board.runner.act(GameAction::ActivateAbility {
        source_id: leonin,
        ability_index: 0,
        payment_mode: Default::default(),
    });
    assert!(again.is_err(), "a habilidade só pode ser ativada uma vez");
}

// ---------------------------------------------------------------------------
// Fatespinner: na manutenção de cada oponente, esse jogador escolhe etapa de
// compra, fase principal ou fase de combate e pula cada ocorrência dela neste
// turno (CR 614.10 + CR 500.11; CR 505.1: as duas fases principais são "a fase
// principal").
// ---------------------------------------------------------------------------

const FATESPINNER: &str = "At the beginning of each opponent's upkeep, that player chooses draw step, main phase, or combat phase. The player skips each instance of the chosen step or phase this turn.";

struct FatespinnerTurn {
    /// Quem respondeu a escolha nomeada, se houve.
    chooser: Option<PlayerId>,
    /// Fases e etapas que começaram no turno 2 (o turno de P1).
    phases: Vec<Phase>,
    /// Mão de P1 no fim do turno 2.
    p1_hand: usize,
}

/// `owner` controla Fatespinner. O jogo vai do fim do turno 1 de P0 até o fim
/// do turno 2 de P1; P1 responde a escolha com `label`.
fn fatespinner_turn(owner: PlayerId, label: &str) -> FatespinnerTurn {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest", "Forest"]);
    s.add_creature_from_oracle(owner, "Fatespinner", 1, 2, FATESPINNER);
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        state.turn_number = 1;
        state.active_player = P0;
        state.phase = Phase::End;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    let mut chooser = None;
    let mut phases = Vec::new();
    for _ in 0..300 {
        if runner.state().turn_number > 2 {
            break;
        }
        let waiting = runner.state().waiting_for.clone();
        let action = match waiting {
            WaitingFor::GameOver { .. } => break,
            WaitingFor::NamedChoice { player, .. } => {
                chooser = Some(player);
                GameAction::ChooseOption {
                    choice: label.to_string(),
                }
            }
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .first()
                .cloned()
                .expect("uma ação legal"),
        };
        let result = runner.act(action).expect("a ação é aceita");
        for event in result.events {
            if let GameEvent::PhaseChanged { phase } = event {
                if runner.state().turn_number == 2 || phase == Phase::Untap {
                    phases.push(phase);
                }
            }
        }
    }
    let p1_hand = runner.state().players[1].hand.len();
    FatespinnerTurn {
        chooser,
        phases,
        p1_hand,
    }
}

fn count(phases: &[Phase], phase: Phase) -> usize {
    phases.iter().filter(|p| **p == phase).count()
}

#[test]
fn fatespinner_opponent_skipping_combat_has_both_main_phases_and_no_combat() {
    let turn = fatespinner_turn(P0, "Combat phase");
    assert_eq!(turn.chooser, Some(P1), "o oponente da vez escolhe");
    assert_eq!(count(&turn.phases, Phase::Draw), 1, "{:?}", turn.phases);
    assert_eq!(
        count(&turn.phases, Phase::PreCombatMain),
        1,
        "{:?}",
        turn.phases
    );
    assert_eq!(
        count(&turn.phases, Phase::PostCombatMain),
        1,
        "{:?}",
        turn.phases
    );
    assert_eq!(
        count(&turn.phases, Phase::BeginCombat),
        0,
        "{:?}",
        turn.phases
    );
    assert_eq!(
        count(&turn.phases, Phase::EndCombat),
        0,
        "{:?}",
        turn.phases
    );
    assert_eq!(turn.p1_hand, 1, "a compra aconteceu");
}

#[test]
fn fatespinner_opponent_skipping_the_main_phase_skips_both_main_phases() {
    let turn = fatespinner_turn(P0, "Main phase");
    assert_eq!(turn.chooser, Some(P1));
    assert_eq!(
        count(&turn.phases, Phase::PreCombatMain),
        0,
        "{:?}",
        turn.phases
    );
    assert_eq!(
        count(&turn.phases, Phase::PostCombatMain),
        0,
        "{:?}",
        turn.phases
    );
    assert_eq!(
        count(&turn.phases, Phase::BeginCombat),
        1,
        "{:?}",
        turn.phases
    );
    assert_eq!(count(&turn.phases, Phase::Draw), 1, "{:?}", turn.phases);
    assert_eq!(count(&turn.phases, Phase::End), 1, "{:?}", turn.phases);
}

#[test]
fn fatespinner_opponent_skipping_the_draw_step_draws_nothing() {
    let turn = fatespinner_turn(P0, "Draw step");
    assert_eq!(turn.chooser, Some(P1));
    assert_eq!(count(&turn.phases, Phase::Draw), 0, "{:?}", turn.phases);
    assert_eq!(
        count(&turn.phases, Phase::PreCombatMain),
        1,
        "{:?}",
        turn.phases
    );
    assert_eq!(
        count(&turn.phases, Phase::BeginCombat),
        1,
        "{:?}",
        turn.phases
    );
    assert_eq!(turn.p1_hand, 0, "nenhuma carta comprada");
}

#[test]
fn fatespinner_does_not_trigger_in_its_controllers_own_upkeep() {
    // Controle: Fatespinner é de P1, então a manutenção de P1 não dispara nada.
    let turn = fatespinner_turn(P1, "Combat phase");
    assert_eq!(turn.chooser, None, "ninguém escolhe");
    assert_eq!(count(&turn.phases, Phase::Draw), 1, "{:?}", turn.phases);
    assert_eq!(
        count(&turn.phases, Phase::PreCombatMain),
        1,
        "{:?}",
        turn.phases
    );
    assert_eq!(
        count(&turn.phases, Phase::BeginCombat),
        1,
        "{:?}",
        turn.phases
    );
    assert_eq!(
        count(&turn.phases, Phase::PostCombatMain),
        1,
        "{:?}",
        turn.phases
    );
    assert_eq!(turn.p1_hand, 1);
}

// ── Hall of Gemstone ────────────────────────────────────────────────────────

const HALL_OF_GEMSTONE: &str = "At the beginning of each player's upkeep, that player chooses a color. Until end of turn, lands tapped for mana produce mana of the chosen color instead of any other color.";

struct HallBoard {
    runner: GameRunner,
    p0_forest: ObjectId,
    p1_forest: ObjectId,
    p1_wastes: ObjectId,
}

fn hall_board() -> HallBoard {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest", "Forest"]);
    s.add_enchantment_from_oracle(P0, "Hall of Gemstone", HALL_OF_GEMSTONE);
    let p0_forest = s.add_basic_land(P0, ManaColor::Green);
    let p1_forest = s.add_basic_land(P1, ManaColor::Green);
    let p1_wastes = s.add_land_from_oracle(P1, "Wastes", "{T}: Add {C}.").id();
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        state.turn_number = 1;
        state.active_player = P0;
        state.phase = Phase::End;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    HallBoard {
        runner,
        p0_forest,
        p1_forest,
        p1_wastes,
    }
}

/// Passes until P1 holds priority in its own precombat main phase, answering
/// the upkeep color choice with `color`. Returns who was asked to choose.
fn hall_advance_to_p1_main(runner: &mut GameRunner, color: &str) -> Option<PlayerId> {
    let mut chooser = None;
    for _ in 0..200 {
        let state = runner.state();
        if state.turn_number == 2
            && state.phase == Phase::PreCombatMain
            && matches!(state.waiting_for, WaitingFor::Priority { player } if player == P1)
        {
            return chooser;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::NamedChoice { player, .. } => {
                chooser = Some(player);
                GameAction::ChooseOption {
                    choice: color.to_string(),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("parada inesperada antes da fase principal de P1: {other:?}"),
        };
        runner.act(action).expect("a ação é aceita");
    }
    panic!("P1 nunca chegou à fase principal");
}

fn hall_tap(runner: &mut GameRunner, land: ObjectId) {
    let (_, _, grouped) = engine::ai_support::legal_actions_full(runner.state());
    let selection = grouped
        .get(&land)
        .into_iter()
        .flatten()
        .find_map(|action| match action {
            GameAction::TapLandForMana { selection } => Some(selection.clone()),
            _ => None,
        })
        .expect("o motor oferece a mana do terreno");
    runner
        .act(GameAction::TapLandForMana { selection })
        .expect("o terreno é virado");
}

fn pool(runner: &GameRunner, player: PlayerId, mana: engine::types::mana::ManaType) -> usize {
    runner.state().players[player.0 as usize]
        .mana_pool
        .count_color(mana)
}

#[test]
fn hall_of_gemstone_turns_a_forest_into_the_color_chosen_in_upkeep() {
    use engine::types::mana::ManaType;
    let mut board = hall_board();
    let chooser = hall_advance_to_p1_main(&mut board.runner, "Blue");
    assert_eq!(chooser, Some(P1), "o jogador da manutenção escolhe a cor");
    hall_tap(&mut board.runner, board.p1_forest);
    assert_eq!(pool(&board.runner, P1, ManaType::Blue), 1);
    assert_eq!(pool(&board.runner, P1, ManaType::Green), 0);
}

#[test]
fn hall_of_gemstone_leaves_colorless_mana_alone() {
    use engine::types::mana::ManaType;
    let mut board = hall_board();
    hall_advance_to_p1_main(&mut board.runner, "Red");
    hall_tap(&mut board.runner, board.p1_wastes);
    assert_eq!(pool(&board.runner, P1, ManaType::Colorless), 1);
    assert_eq!(pool(&board.runner, P1, ManaType::Red), 0);
}

#[test]
fn hall_of_gemstone_changes_nothing_before_any_upkeep_choice() {
    use engine::types::mana::ManaType;
    let mut board = hall_board();
    // Controle: ainda no turno 1, nenhuma manutenção disparou o Hall.
    hall_tap(&mut board.runner, board.p0_forest);
    assert_eq!(pool(&board.runner, P0, ManaType::Green), 1);
    assert_eq!(pool(&board.runner, P0, ManaType::Blue), 0);
}

#[test]
fn hall_of_gemstone_choice_ends_with_the_turn() {
    use engine::types::mana::ManaType;
    let mut board = hall_board();
    hall_advance_to_p1_main(&mut board.runner, "Blue");
    // Avança até a manutenção do turno 3, com o novo gatilho do Hall ainda na
    // pilha: a escolha de P1 no turno 2 já expirou e nada novo foi escolhido.
    for _ in 0..200 {
        let state = board.runner.state();
        if state.turn_number == 3
            && !state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0)
        {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            other => panic!("parada inesperada: {other:?}"),
        };
        board.runner.act(action).expect("a ação é aceita");
    }
    assert_eq!(board.runner.state().turn_number, 3);
    assert_eq!(board.runner.state().phase, Phase::Upkeep);
    hall_tap(&mut board.runner, board.p0_forest);
    assert_eq!(pool(&board.runner, P0, ManaType::Green), 1);
    assert_eq!(pool(&board.runner, P0, ManaType::Blue), 0);
}
