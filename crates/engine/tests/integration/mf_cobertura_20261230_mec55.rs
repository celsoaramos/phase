//! MagicFinder coverage, lane C (mec55): cards from the marcadas-C triage
//! played through the engine with their real Oracle text, each beside a
//! control case, on a three-player table where the text names a player.

use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityKind, ChosenAttribute, Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

// ---------------------------------------------------------------------------
// Bounty of Skemfar
// ---------------------------------------------------------------------------

const BOUNTY_OF_SKEMFAR: &str = "Reveal the top six cards of your library. You may put up to one land card from among them onto the battlefield tapped and up to one Elf card from among them into your hand. Put the rest on the bottom of your library in a random order.";

struct BountyBoard {
    runner: GameRunner,
    land: ObjectId,
    elf: ObjectId,
    bear: ObjectId,
    revealed: Vec<ObjectId>,
}

/// Three players, P0's main phase. The top six of P0's library hold a Forest,
/// an Elf, a non-Elf creature and three more lands; a seventh card sits below.
fn cast_bounty() -> BountyBoard {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_to_library_top(P0, "Deep Card", 1, 1);
    let mut revealed = Vec::new();
    for name in ["Plains A", "Plains B", "Plains C"] {
        revealed.push(s.add_land_to_library_top(P0, name).id());
    }
    let bear = s.add_creature_to_library_top(P0, "Bear", 2, 2).id();
    revealed.push(bear);
    let elf = s
        .add_creature_to_library_top(P0, "Elf Scout", 1, 1)
        .with_subtypes(vec!["Elf"])
        .id();
    revealed.push(elf);
    let land = s.add_land_to_library_top(P0, "Forest").id();
    revealed.push(land);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Bounty of Skemfar", false, BOUNTY_OF_SKEMFAR)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]); 3],
    );
    let mut runner = s.build();
    runner.cast(spell).resolve();
    BountyBoard {
        runner,
        land,
        elf,
        bear,
        revealed,
    }
}

/// Answers each keep prompt with `pick(kept_destination, selectable)`, until
/// the resolution ends. Returns the destinations of the prompts seen.
fn answer_keeps(
    runner: &mut GameRunner,
    mut pick: impl FnMut(Option<Zone>, &[ObjectId]) -> Vec<ObjectId>,
) -> Vec<Option<Zone>> {
    let mut seen = Vec::new();
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DigChoice {
                kept_destination,
                selectable_cards,
                ..
            } => {
                seen.push(kept_destination);
                let cards = pick(kept_destination, &selectable_cards);
                runner.act(GameAction::SelectCards { cards }).expect("keep");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("resolve");
            }
            _ => break,
        }
    }
    seen
}

#[test]
fn bounty_of_skemfar_puts_the_land_tapped_and_the_elf_in_hand() {
    let mut board = cast_bounty();
    let (land, elf, bear) = (board.land, board.elf, board.bear);
    let mut hand_offer = Vec::new();
    let seen = answer_keeps(&mut board.runner, |dest, selectable| match dest {
        Some(Zone::Battlefield) => vec![land],
        Some(Zone::Hand) => {
            hand_offer = selectable.to_vec();
            vec![elf]
        }
        _ => Vec::new(),
    });
    assert_eq!(seen, vec![Some(Zone::Battlefield), Some(Zone::Hand)]);
    assert_eq!(hand_offer, vec![elf], "only the Elf can go to the hand");
    let state = board.runner.state();
    assert_eq!(state.objects[&land].zone, Zone::Battlefield);
    assert!(state.objects[&land].tapped, "the land enters tapped");
    assert_eq!(state.objects[&elf].zone, Zone::Hand);
    assert_eq!(state.objects[&bear].zone, Zone::Library);
    let library: Vec<ObjectId> = state.players[P0.0 as usize]
        .library
        .iter()
        .copied()
        .collect();
    let mut bottom: Vec<ObjectId> = library[1..].to_vec();
    bottom.sort();
    let mut rest: Vec<ObjectId> = board
        .revealed
        .iter()
        .copied()
        .filter(|id| *id != land && *id != elf)
        .collect();
    rest.sort();
    assert_eq!(bottom, rest, "the other four go to the bottom");
    assert!(state.stack.is_empty());
}

#[test]
fn bounty_of_skemfar_both_keeps_are_optional() {
    let mut board = cast_bounty();
    let seen = answer_keeps(&mut board.runner, |_, _| Vec::new());
    assert_eq!(seen, vec![Some(Zone::Battlefield), Some(Zone::Hand)]);
    let state = board.runner.state();
    assert_eq!(state.objects[&board.land].zone, Zone::Library);
    assert_eq!(state.objects[&board.elf].zone, Zone::Library);
    assert_eq!(
        state.players[P0.0 as usize].library.len(),
        7,
        "all six go back under the deep card"
    );
    assert!(state.stack.is_empty());
}
