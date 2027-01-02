//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 42: escolher cartas
//! reveladas e mandar as escolhidas para zonas diferentes conforme o tipo,
//! jogado pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const HEW_THE_ENTWOOD: &str = "Sacrifice any number of lands. Reveal the top X cards of your library, where X is the number of lands sacrificed this way. Choose any number of artifact and/or land cards revealed this way. Put all nonland cards chosen this way onto the battlefield, then put all land cards chosen this way onto the battlefield tapped, then put the rest on the bottom of your library in a random order.";

struct Table {
    runner: GameRunner,
    spell: ObjectId,
    lands: [ObjectId; 3],
    relic: ObjectId,
    vale: ObjectId,
    bear: ObjectId,
    deep: ObjectId,
}

/// Three players. P0 controls three lands and holds a free Hew the Entwood;
/// its library is, from the top: an artifact, a land, a creature, then a
/// fourth card that no reveal reaches.
fn table() -> Table {
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    let lands = [
        sc.add_land(P0, "Field A").id(),
        sc.add_land(P0, "Field B").id(),
        sc.add_land(P0, "Field C").id(),
    ];
    sc.add_land(P1, "Their Field");
    // Added bottom-up: each call puts the card on top.
    let deep = sc.add_spell_to_library_top(P0, "Deep Card", false).id();
    let bear = sc
        .add_spell_to_library_top(P0, "Bear Card", false)
        .as_creature()
        .id();
    let vale = sc.add_land_to_library_top(P0, "Vale").id();
    let relic = sc
        .add_spell_to_library_top(P0, "Relic", false)
        .as_artifact()
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Hew the Entwood", false, HEW_THE_ENTWOOD)
        .id();
    Table {
        runner: sc.build(),
        spell,
        lands,
        relic,
        vale,
        bear,
        deep,
    }
}

/// Casts the spell, sacrifices `sacrificed`, keeps `kept` from the revealed
/// cards, and lets the spell finish. Returns the cards the reveal offered.
fn resolve(t: &mut Table, sacrificed: &[ObjectId], kept: &[ObjectId]) -> Vec<ObjectId> {
    t.runner.cast(t.spell).commit();
    let mut offered = Vec::new();
    for _ in 0..40 {
        match t.runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice { player, .. } => {
                assert_eq!(player, P0);
                t.runner
                    .act(GameAction::SelectCards {
                        cards: sacrificed.to_vec(),
                    })
                    .expect("the lands are P0's to sacrifice");
            }
            WaitingFor::DigChoice { player, cards, .. } => {
                assert_eq!(player, P0);
                offered = cards;
                t.runner
                    .act(GameAction::SelectCards {
                        cards: kept.to_vec(),
                    })
                    .expect("the chosen cards are artifact or land cards");
            }
            WaitingFor::Priority { .. } if !t.runner.state().stack.is_empty() => {
                t.runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    offered
}

fn zone(t: &Table, id: ObjectId) -> Zone {
    t.runner.state().objects[&id].zone
}

fn tapped(t: &Table, id: ObjectId) -> bool {
    t.runner.state().objects[&id].tapped
}

/// CR 701.21a + CR 701.20a + CR 608.2c: three lands sacrificed reveal three
/// cards; of the artifact and the land chosen, the artifact enters untapped and
/// the land enters tapped; the creature, not choosable, goes to the bottom.
#[test]
fn hew_the_entwood_puts_chosen_artifacts_and_lands_onto_the_battlefield() {
    let mut t = table();
    let lands = t.lands;
    let kept = [t.relic, t.vale];
    let offered = resolve(&mut t, &lands, &kept);
    let mut seen = offered.clone();
    seen.sort();
    let mut expected = vec![t.relic, t.vale, t.bear];
    expected.sort();
    assert_eq!(seen, expected, "X is the three lands sacrificed");
    for land in t.lands {
        assert_eq!(zone(&t, land), Zone::Graveyard);
    }
    assert_eq!(zone(&t, t.relic), Zone::Battlefield);
    assert!(!tapped(&t, t.relic), "a nonland card enters untapped");
    assert_eq!(zone(&t, t.vale), Zone::Battlefield);
    assert!(tapped(&t, t.vale), "a land card enters tapped");
    assert_eq!(zone(&t, t.bear), Zone::Library);
    let library = &t.runner.state().players[0].library;
    assert_eq!(
        library.front(),
        Some(&t.deep),
        "the unrevealed card is on top"
    );
    assert_eq!(library.back(), Some(&t.bear), "the rest go to the bottom");
    assert_eq!(t.runner.state().objects[&t.relic].controller, P0);
    let _ = P2;
}

/// Control: choosing none of them puts every revealed card on the bottom, and
/// sacrificing one land reveals only one card.
#[test]
fn hew_the_entwood_puts_unchosen_cards_on_the_bottom() {
    let mut t = table();
    let one = [t.lands[0]];
    let offered = resolve(&mut t, &one, &[]);
    assert_eq!(
        offered,
        vec![t.relic],
        "one land sacrificed reveals one card"
    );
    assert_eq!(zone(&t, t.relic), Zone::Library);
    assert_eq!(zone(&t, t.lands[1]), Zone::Battlefield);
    let library = &t.runner.state().players[0].library;
    assert_eq!(library.front(), Some(&t.vale));
    assert_eq!(library.back(), Some(&t.relic));
}
