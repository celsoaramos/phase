//! Relatos da mesa de 01/01/2027 (rodada das 05h UTC).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const SANDSTONE_ORACLE: &str = "Flying\nWhen this creature enters, choose an opponent. If that player has more cards in hand than you, draw cards equal to the difference.";
const SLITHERMUSE: &str = "When this creature leaves the battlefield, choose an opponent. If that player has more cards in hand than you, draw cards equal to the difference.";
const P2: PlayerId = PlayerId(2);

fn hand(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

/// Mesa de 3: P0 com uma carta, P1 com quatro, P2 sem nenhuma.
fn table() -> GameScenario {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    scenario.with_cards_in_hand(P0, &["Hedron"]);
    scenario.with_cards_in_hand(P1, &["A", "B", "C", "D"]);
    scenario
}

/// Passa até a pilha esvaziar, escolhendo `opponent` quando o gatilho pergunta.
fn settle_choosing(runner: &mut GameRunner, opponent: PlayerId) {
    let mut asked = 0;
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::NamedChoice { player, .. } => {
                assert_eq!(player, P0);
                asked += 1;
                GameAction::ChooseOption {
                    choice: opponent.0.to_string(),
                }
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("the game goes on");
    }
    assert_eq!(asked, 1, "the trigger asks for one opponent");
}

fn cast_sandstone_oracle(opponent: PlayerId) -> GameRunner {
    let mut scenario = table();
    let oracle = scenario
        .add_creature_to_hand_from_oracle(P0, "Sandstone Oracle", 4, 4, SANDSTONE_ORACLE)
        .with_mana_cost(ManaCost::generic(7))
        .id();
    let mut runner = scenario.build();
    for _ in 0..7 {
        let _ = runner.state_mut().add_mana_to_pool(
            P0,
            ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]),
        );
    }
    let card_id = runner.state().objects[&oracle].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: oracle,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    settle_choosing(&mut runner, opponent);
    runner
}

/// Relato c83ba6fc: oponente com quatro cartas, eu com uma, e a Sandstone Oracle não comprava.
#[test]
fn sandstone_oracle_draws_up_to_the_chosen_opponents_hand() {
    let runner = cast_sandstone_oracle(P1);
    assert_eq!(hand(&runner, P0), 4);
    assert_eq!(hand(&runner, P1), 4);
}

/// Controle: o escolhido é o que tem menos cartas, e nada acontece.
#[test]
fn sandstone_oracle_reads_only_the_chosen_opponent() {
    let runner = cast_sandstone_oracle(P2);
    assert_eq!(hand(&runner, P0), 1);
    assert_eq!(hand(&runner, P2), 0);
}

/// A mesma frase num gatilho de saída.
#[test]
fn slithermuse_draws_the_difference_when_it_leaves() {
    for (opponent, expected) in [(P1, 4), (P2, 1)] {
        let mut scenario = table();
        let muse = scenario
            .add_creature_from_oracle(P0, "Slithermuse", 3, 3, SLITHERMUSE)
            .id();
        let mut runner = scenario.build();
        runner
            .state_mut()
            .objects
            .get_mut(&muse)
            .expect("muse")
            .damage_marked = 3;
        // A primeira passagem confere as ações baseadas no estado, e o gatilho entra na pilha.
        runner.act(GameAction::PassPriority).expect("pass");
        settle_choosing(&mut runner, opponent);
        assert_eq!(hand(&runner, P0), expected, "chose {opponent:?}");
    }
}
