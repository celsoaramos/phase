//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 42: para cada
//! oponente, pôr do cemitério dele uma criatura que foi para lá da biblioteca
//! neste turno, jogado pelo motor com o texto Oracle verbatim.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const THE_WEAVER_KING: &str = "Shadow (This creature can block or be blocked by only creatures with shadow.)\nWhenever The Weaver King deals combat damage to a player, they mill that many cards. Then for each opponent, put a creature card from that player's graveyard that was put there from their library this turn onto the battlefield under your control.";

struct Table {
    runner: GameRunner,
    king: ObjectId,
    beast: ObjectId,
    rock: ObjectId,
    cat: ObjectId,
    deep: ObjectId,
    old_ghoul: ObjectId,
    far_ghoul: ObjectId,
}

/// Three players. P0 controls The Weaver King (3/6). P1's library is, from the
/// top: a creature, a noncreature, a creature, then a fourth card; P1's
/// graveyard already holds a creature from an earlier turn, and so does P2's.
fn table() -> Table {
    let mut sc = GameScenario::new_n_player(3, 17);
    sc.at_phase(Phase::PreCombatMain);
    let king = sc
        .add_creature_from_oracle(P0, "The Weaver King", 3, 6, THE_WEAVER_KING)
        .id();
    // Added bottom-up: each call puts the card on top.
    let deep = sc.add_card_to_library_top(P1, "Deep Card");
    let cat = sc.add_creature_to_library_top(P1, "Milled Cat", 1, 1).id();
    let rock = sc.add_card_to_library_top(P1, "Milled Rock");
    let beast = sc
        .add_creature_to_library_top(P1, "Milled Beast", 4, 4)
        .id();
    let old_ghoul = sc.add_creature_to_graveyard(P1, "Old Ghoul", 2, 2).id();
    let far_ghoul = sc.add_creature_to_graveyard(P2, "Far Ghoul", 2, 2).id();
    Table {
        runner: sc.build(),
        king,
        beast,
        rock,
        cat,
        deep,
        old_ghoul,
        far_ghoul,
    }
}

/// Attacks P1 with the King and answers each choice of a graveyard card with
/// `pick`. Returns what each choice offered.
fn attack(t: &mut Table, pick: ObjectId) -> Vec<Vec<ObjectId>> {
    t.runner
        .state_mut()
        .objects
        .get_mut(&t.king)
        .unwrap()
        .summoning_sick = false;
    t.runner.advance_to_combat();
    t.runner
        .declare_attackers(&[(t.king, AttackTarget::Player(P1))])
        .expect("the King attacks");
    let mut offers = Vec::new();
    for _ in 0..60 {
        let action = match t.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0);
                offers.push(cards.clone());
                GameAction::SelectCards { cards: vec![pick] }
            }
            WaitingFor::Priority { .. }
                if t.runner.state().stack.is_empty()
                    && t.runner.state().phase >= Phase::EndCombat =>
            {
                break
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        t.runner.act(action).expect("a legal answer");
    }
    offers
}

fn zone(t: &Table, id: ObjectId) -> Zone {
    t.runner.state().objects[&id].zone
}

/// CR 510.2 + CR 701.17a + CR 404.1 + CR 110.2a: three combat damage mills
/// three; only the creature cards milled this turn are offered, one is put
/// onto the battlefield under P0's control, and P2's graveyard offers
/// nothing.
#[test]
fn the_weaver_king_takes_a_creature_milled_this_turn() {
    let mut t = table();
    let beast = t.beast;
    let offers = attack(&mut t, beast);
    assert_eq!(
        offers.len(),
        1,
        "only P1's graveyard has a choice: {offers:?}"
    );
    let mut offered = offers[0].clone();
    offered.sort();
    let mut expected = vec![t.beast, t.cat];
    expected.sort();
    assert_eq!(
        offered, expected,
        "only creatures put there from the library"
    );
    assert_eq!(zone(&t, t.beast), Zone::Battlefield);
    assert_eq!(t.runner.state().objects[&t.beast].controller, P0);
    assert_eq!(zone(&t, t.cat), Zone::Graveyard);
    assert_eq!(zone(&t, t.rock), Zone::Graveyard);
    assert_eq!(zone(&t, t.deep), Zone::Library);
    assert_eq!(zone(&t, t.old_ghoul), Zone::Graveyard);
    assert_eq!(zone(&t, t.far_ghoul), Zone::Graveyard);
}

/// CR 608.2c: the pick decides which creature comes back.
#[test]
fn the_weaver_king_puts_the_chosen_creature() {
    let mut t = table();
    let cat = t.cat;
    attack(&mut t, cat);
    assert_eq!(zone(&t, t.cat), Zone::Battlefield);
    assert_eq!(t.runner.state().objects[&t.cat].controller, P0);
    assert_eq!(zone(&t, t.beast), Zone::Graveyard);
}
