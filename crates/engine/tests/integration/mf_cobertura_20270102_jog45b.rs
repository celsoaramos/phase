//! CR 404.2 + CR 608.2d: Phyrexian Grimoire — "{4}, {T}: Target opponent
//! chooses one of the top two cards of your graveyard. Exile that card and put
//! the other one into your hand." The targeted opponent picks between the two
//! topmost cards of the activator's graveyard; the pick is exiled and the other
//! goes to the activator's hand.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityKind, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const GRIMOIRE: &str = "{4}, {T}: Target opponent chooses one of the top two cards of your graveyard. Exile that card and put the other one into your hand.";

fn named(runner: &GameRunner, name: &str) -> ObjectId {
    runner
        .state()
        .graveyard_of(P0)
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == name)
        .expect("card in P0's graveyard")
}

/// Three players. P0's graveyard holds `pile` (bottom first); P0 activates
/// the Grimoire at P2, and the chooser picks `pick`. Returns the runner, the
/// player asked and the cards offered.
fn grimoire(pile: &[&str], pick: &str) -> (GameRunner, Option<PlayerId>, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_graveyard(P0, pile);
    sc.with_graveyard(P1, &["Their Card"]);
    let grimoire = sc
        .add_artifact_from_oracle(P0, "Phyrexian Grimoire", GRIMOIRE)
        .id();
    sc.with_mana_pool(
        P0,
        (0..4)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    let index = runner.state().objects[&grimoire]
        .abilities
        .iter()
        .position(|a| matches!(a.kind, AbilityKind::Activated))
        .expect("activated ability");
    let pick = named(&runner, pick);
    runner
        .act(GameAction::ActivateAbility {
            source_id: grimoire,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate");
    let mut chooser = None;
    let mut offered = Vec::new();
    for _ in 0..40 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && chooser.is_some()
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P2)),
                    })
                    .expect("target P2");
            }
            WaitingFor::ManaPayment { .. } | WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                chooser = Some(player);
                offered = cards.clone();
                runner
                    .act(GameAction::SelectCards { cards: vec![pick] })
                    .expect("choose");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty(), "the ability resolved");
    (runner, chooser, offered)
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// The targeted opponent sees only the two topmost cards, exiles the one they
/// pick, and the other goes to P0's hand; the card beneath stays.
#[test]
fn phyrexian_grimoire_exiles_the_pick_and_returns_the_other() {
    let (runner, chooser, offered) =
        grimoire(&["Bottom Card", "Middle Card", "Top Card"], "Top Card");
    assert_eq!(chooser, Some(P2), "the targeted opponent chooses");
    let by_name = |name: &str| {
        runner
            .state()
            .objects
            .iter()
            .find(|(_, o)| o.name == name && o.owner == P0)
            .map(|(id, _)| *id)
            .expect("card exists")
    };
    let (bottom, middle, top) = (
        by_name("Bottom Card"),
        by_name("Middle Card"),
        by_name("Top Card"),
    );
    assert_eq!(offered.len(), 2);
    assert!(offered.contains(&middle) && offered.contains(&top));
    assert!(!offered.contains(&bottom), "only the top two are offered");
    assert_eq!(zone_of(&runner, top), Zone::Exile);
    assert_eq!(zone_of(&runner, middle), Zone::Hand);
    assert!(runner.state().players[0].hand.contains(&middle));
    assert_eq!(zone_of(&runner, bottom), Zone::Graveyard);
    assert_eq!(runner.state().graveyard_of(P1).len(), 1);
}

/// Control: picking the lower of the two exiles it and returns the topmost.
#[test]
fn phyrexian_grimoire_picking_the_second_card_returns_the_top_one() {
    let (runner, _, _) = grimoire(&["Bottom Card", "Middle Card", "Top Card"], "Middle Card");
    let find = |name: &str| {
        runner
            .state()
            .objects
            .iter()
            .find(|(_, o)| o.name == name && o.owner == P0)
            .map(|(id, _)| *id)
            .expect("card exists")
    };
    assert_eq!(zone_of(&runner, find("Middle Card")), Zone::Exile);
    assert_eq!(zone_of(&runner, find("Top Card")), Zone::Hand);
    assert_eq!(zone_of(&runner, find("Bottom Card")), Zone::Graveyard);
}
