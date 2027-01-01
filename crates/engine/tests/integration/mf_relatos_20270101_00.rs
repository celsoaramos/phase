//! Relatos da mesa de 31/12/2026 e 01/01/2027 (rodada das 00h UTC).

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const SECOND_GUESS: &str = "Counter target spell that's the second spell cast this turn.";
const DRAW: &str = "Draw a card.";
const WARP_SPEED: &str = "Lands you control enter untapped.\nWhen this enchantment enters, search your library for a basic land card or Planet card, reveal it, put it into your hand, then shuffle.\nStrange new worlds — {7}{U}{U}, Sacrifice this enchantment: Draw two cards. This ability costs {X} less to activate, where X is the number of differently named lands you control.";
const PORT_TOWN: &str = "As this land enters, you may reveal a Plains or Island card from your hand. If you don't, this land enters tapped.\n{T}: Add {W} or {U}.";

fn cast_action(runner: &GameRunner, spell: ObjectId) -> Option<GameAction> {
    legal_actions(runner.state()).into_iter().find(
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell),
    )
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let action = cast_action(runner, spell).expect("the spell is castable");
    runner.act(action).expect("the cast is accepted");
}

fn pass(runner: &mut GameRunner) {
    runner.act(GameAction::PassPriority).expect("pass");
}

/// Dois feitiços instantâneos de P0, um de P1 e a Second Guess na mão de P1.
fn guess_board() -> (GameRunner, [ObjectId; 2], ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    let mine = ["Opt", "Consider"].map(|name| {
        scenario
            .add_spell_to_hand_from_oracle(P0, name, true, DRAW)
            .id()
    });
    let theirs = scenario
        .add_spell_to_hand_from_oracle(P1, "Brainstorm", true, DRAW)
        .id();
    let guess = scenario
        .add_spell_to_hand_from_oracle(P1, "Second Guess", true, SECOND_GUESS)
        .id();
    (scenario.build(), mine, theirs, guess)
}

/// Relato ebde4676: a Second Guess anulou a PRIMEIRA mágica do turno.
#[test]
fn second_guess_cannot_target_the_first_spell_of_the_turn() {
    let (mut runner, mine, _, guess) = guess_board();
    cast(&mut runner, mine[0]);
    pass(&mut runner);
    assert!(matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1));
    assert!(
        cast_action(&runner, guess).is_none(),
        "the only spell on the stack is the first one cast this turn"
    );
}

#[test]
fn second_guess_counters_the_second_spell_of_the_turn() {
    let (mut runner, mine, _, guess) = guess_board();
    cast(&mut runner, mine[0]);
    pass(&mut runner);
    pass(&mut runner);
    assert!(runner.state().stack.is_empty(), "the first spell resolved");
    cast(&mut runner, mine[1]);
    let hand = runner.state().players[0].hand.len();
    pass(&mut runner);
    cast(&mut runner, guess);
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(mine[1])),
            })
            .expect("the second spell is a legal target");
    }
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&mine[1]].zone, Zone::Graveyard);
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand,
        "the second spell was countered, so it drew nothing"
    );
}

/// "Cast this turn" conta a mágica de QUALQUER jogador: a resposta de P1 é a segunda, e a
/// terceira mágica (a própria Second Guess) não muda a posição das outras duas.
#[test]
fn second_guess_counts_every_players_spells() {
    let (mut runner, mine, theirs, guess) = guess_board();
    cast(&mut runner, mine[0]);
    pass(&mut runner);
    cast(&mut runner, theirs);
    cast(&mut runner, guess);
    // Com um alvo só, o motor escolhe sozinho; com escolha, só a segunda é oferecida.
    if let WaitingFor::TargetSelection { .. } = &runner.state().waiting_for {
        assert!(!legal_actions(runner.state()).iter().any(|action| matches!(
            action,
            GameAction::ChooseTarget { target: Some(engine::types::ability::TargetRef::Object(id)) }
                if *id == mine[0]
        )));
        runner
            .act(GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(theirs)),
            })
            .expect("P1's own spell is the second one");
    }
    let (my_hand, their_hand) = (
        runner.state().players[0].hand.len(),
        runner.state().players[1].hand.len(),
    );
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[1].hand.len(), their_hand);
    assert_eq!(runner.state().players[0].hand.len(), my_hand + 1);
}

/// Baixa o Port Town com a Warp Speed em campo e devolve se ele ficou virado.
/// `first` = trecho da descrição do efeito aplicado primeiro; `reveal` = revela a Island.
fn port_town_tapped(warp: bool, first: &str, reveal: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Plains"; 12]);
    if warp {
        scenario.add_enchantment_from_oracle(P0, "Warp Speed", WARP_SPEED);
    }
    let town = {
        let mut b = scenario.add_land_to_hand(P0, "Port Town");
        b.from_oracle_text(PORT_TOWN);
        b.id()
    };
    let island = {
        let mut b = scenario.add_land_to_hand(P0, "Island");
        b.with_subtypes(vec!["Island"]);
        b.id()
    };
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&town].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: town,
            card_id,
        })
        .expect("Port Town is playable");
    let mut ordered = false;
    for _ in 0..6 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ReplacementChoice { candidates, .. } => {
                ordered = true;
                let index = candidates
                    .iter()
                    .position(|c| c.source_name == first)
                    .unwrap_or_else(|| panic!("{first} is not offered: {candidates:?}"));
                runner
                    .act(GameAction::ChooseReplacement { index })
                    .expect("the order is accepted");
            }
            WaitingFor::RevealChoice { .. } => {
                let cards = if reveal { vec![island] } else { vec![] };
                runner
                    .act(GameAction::SelectCards { cards })
                    .expect("the reveal answer is accepted");
            }
            _ => break,
        }
    }
    assert_eq!(ordered, warp, "the two effects are ordered by the player");
    assert_eq!(runner.state().objects[&town].zone, Zone::Battlefield);
    runner.state().objects[&town].tapped
}

/// Relato 1eda0039: Warp Speed aplicada por ÚLTIMO deixa a terra desvirada, mesmo sem revelar
/// (CR 616.1f). O "if you don't" do Port Town virava a terra depois da entrada.
#[test]
fn warp_speed_applied_last_keeps_port_town_untapped() {
    assert!(!port_town_tapped(true, "Port Town", false));
    assert!(!port_town_tapped(true, "Port Town", true));
}

#[test]
fn port_town_applied_last_still_enters_tapped() {
    assert!(port_town_tapped(true, "Warp Speed", false));
    assert!(!port_town_tapped(true, "Warp Speed", true));
}

#[test]
fn port_town_alone_is_unchanged() {
    assert!(port_town_tapped(false, "", false));
    assert!(!port_town_tapped(false, "", true));
}

/// Duas terras que entram viradas concordam: sem pergunta de ordem.
#[test]
fn reveal_land_and_another_enters_tapped_effect_ask_no_order() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(
        P1,
        "Kismet",
        "Artifacts, creatures, and lands your opponents control enter tapped.",
    );
    let town = {
        let mut b = scenario.add_land_to_hand(P0, "Port Town");
        b.from_oracle_text(PORT_TOWN);
        b.id()
    };
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&town].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: town,
            card_id,
        })
        .expect("Port Town is playable");
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::ReplacementChoice { .. }
        ),
        "the order cannot matter"
    );
    assert!(runner.state().objects[&town].tapped);
}
