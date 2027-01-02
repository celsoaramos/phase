//! Cobertura (faixa C, mec61): Kami of Jealous Thirst — the drain ability's
//! self-discount once its controller has drawn three cards this turn.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::CastPaymentMode;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const KAMI: &str = "Deathtouch\n{4}{B}: Each opponent loses 2 life and you gain 2 life. This ability costs {4}{B} less to activate if you've drawn three or more cards this turn. Activate only once each turn.";

fn pool(color: ManaType, amount: usize) -> Vec<ManaUnit> {
    (0..amount)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
}

fn activate(runner: &mut GameRunner, source: ObjectId) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

/// Who draws before the activation.
#[derive(Clone, Copy, Debug)]
enum Drawer {
    Controller(u32),
    EachOpponent(u32),
}

/// Three players; P0 controls the Kami in its first main phase with
/// `black` {B} and `generic` {C} floating, after `drawer` drew with a free
/// sorcery. Returns the runner and the Kami.
fn kami_board(drawer: Drawer, black: usize, generic: usize) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::PreCombatMain);
    for player in [P0, P1, P2] {
        for index in 0..6 {
            s.add_card_to_library_top(player, &format!("Quiet Card {index}"));
        }
    }
    let kami = s
        .add_creature_from_oracle(P0, "Kami of Jealous Thirst", 1, 3, KAMI)
        .id();
    let text = match drawer {
        Drawer::Controller(n) => format!("Draw {} cards.", number(n)),
        Drawer::EachOpponent(n) => format!("Each opponent draws {} cards.", number(n)),
    };
    let draw = s
        .add_spell_to_hand_from_oracle(P0, "Quiet Study", false, &text)
        .with_mana_cost(ManaCost::Cost {
            shards: Vec::new(),
            generic: 0,
        })
        .id();
    let mut floating = pool(ManaType::Black, black);
    floating.extend(pool(ManaType::Colorless, generic));
    s.with_mana_pool(P0, floating);
    let mut runner = s.build();
    let card_id = runner.state().objects[&draw].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: draw,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast the draw spell");
    runner.resolve_top();
    (runner, kami)
}

fn number(n: u32) -> &'static str {
    match n {
        2 => "two",
        3 => "three",
        _ => unreachable!("only two and three are used"),
    }
}

/// CR 601.2f + CR 602.2b + CR 118.7: after three draws the ability costs
/// nothing; each opponent loses 2 life and P0 gains 2.
#[test]
fn kami_of_jealous_thirst_is_free_after_three_draws() {
    let (mut runner, kami) = kami_board(Drawer::Controller(3), 0, 0);
    assert!(activate(&mut runner, kami), "free after three draws");
    runner.resolve_top();
    assert_eq!(life(&runner, P1), 18);
    assert_eq!(life(&runner, P2), 18);
    assert_eq!(life(&runner, P0), 22);
}

/// CR 602.5b: "Activate only once each turn" — a second activation the same
/// turn is refused even when it would be free.
#[test]
fn kami_of_jealous_thirst_activates_only_once_each_turn() {
    let (mut runner, kami) = kami_board(Drawer::Controller(3), 0, 0);
    assert!(activate(&mut runner, kami));
    runner.resolve_top();
    assert!(!activate(&mut runner, kami), "once each turn");
}

/// CR 601.2f: the discount's condition reads the controller's own draws —
/// two draws, or three draws by the opponents, leave the full {4}{B}; with
/// {4}{B} floating the ability is still activatable.
#[test]
fn kami_of_jealous_thirst_charges_full_cost_otherwise() {
    for (drawer, black, generic, legal) in [
        (Drawer::Controller(2), 0, 0, false),
        (Drawer::EachOpponent(3), 0, 0, false),
        (Drawer::Controller(2), 1, 4, true),
    ] {
        let (mut runner, kami) = kami_board(drawer, black, generic);
        assert_eq!(
            activate(&mut runner, kami),
            legal,
            "{drawer:?} with {black} black and {generic} colorless"
        );
    }
}
