//! MagicFinder coverage block cel74: Benthic Explorers — "{T}, Untap a tapped land an
//! opponent controls: Add one mana of any type that land could produce." The payer chooses
//! the land as the cost is paid (CR 118.3 + CR 601.2h), and "that land" is that cost-paid
//! land, read for what it could produce (CR 106.7 + CR 608.2k).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{
    CastPaymentMode, ManaChoice, ManaChoicePrompt, PayCostKind, WaitingFor,
};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaType};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const BENTHIC_EXPLORERS: &str = "{T}, Untap a tapped land an opponent controls: Add one mana \
                                 of any type that land could produce.";
const DUAL_LAND: &str = "{T}: Add {U} or {B}.";

struct Table {
    runner: GameRunner,
    explorers: ObjectId,
    island: ObjectId,
    mountain: ObjectId,
    dual: ObjectId,
    own_forest: ObjectId,
    untapped_plains: ObjectId,
}

/// Three players: P0 has Benthic Explorers and a tapped Forest; P1 a tapped Island and an
/// untapped Plains; P2 a tapped Mountain and a tapped land that taps for {U} or {B}.
fn table() -> Table {
    let mut scenario = GameScenario::new_n_player(3, 5);
    scenario.at_phase(Phase::PreCombatMain);
    let explorers = scenario
        .add_creature_from_oracle(P0, "Benthic Explorers", 2, 4, BENTHIC_EXPLORERS)
        .id();
    let own_forest = scenario.add_basic_land(P0, ManaColor::Green);
    let island = scenario.add_basic_land(P1, ManaColor::Blue);
    let untapped_plains = scenario.add_basic_land(P1, ManaColor::White);
    let mountain = scenario.add_basic_land(P2, ManaColor::Red);
    let dual = scenario
        .add_land_from_oracle(P2, "Sunken Crossing", DUAL_LAND)
        .id();
    let mut runner = scenario.build();
    for land in [own_forest, island, mountain, dual] {
        runner.state_mut().objects.get_mut(&land).unwrap().tapped = true;
    }
    Table {
        runner,
        explorers,
        island,
        mountain,
        dual,
        own_forest,
        untapped_plains,
    }
}

fn activate(runner: &mut GameRunner, explorers: ObjectId) -> Result<(), String> {
    runner
        .act(GameAction::ActivateAbility {
            source_id: explorers,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|_| ())
        .map_err(|error| format!("{error:?}"))
}

fn pool(runner: &GameRunner, player: PlayerId) -> Vec<ManaType> {
    runner.state().players[player.0 as usize]
        .mana_pool
        .units()
        .map(|unit| unit.color)
        .collect()
}

fn tapped(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].tapped
}

/// CR 118.3 + CR 601.2h: the choice offers exactly the tapped lands P0's opponents control
/// (both of them), never P0's own tapped land or an opponent's untapped one.
#[test]
fn benthic_explorers_offers_the_tapped_lands_of_each_opponent() {
    let mut t = table();
    activate(&mut t.runner, t.explorers).expect("activates");
    let WaitingFor::PayCost {
        player,
        kind: PayCostKind::EffectOnChosen { .. },
        choices,
        ..
    } = &t.runner.state().waiting_for
    else {
        panic!(
            "expected the land choice, got {:?}",
            t.runner.state().waiting_for
        );
    };
    assert_eq!(*player, P0);
    let mut offered = choices.clone();
    offered.sort();
    let mut expected = vec![t.island, t.mountain, t.dual];
    expected.sort();
    assert_eq!(offered, expected);
    assert!(!choices.contains(&t.own_forest));
    assert!(!choices.contains(&t.untapped_plains));
    assert!(
        !tapped(&t.runner, t.explorers),
        "no cost is paid before the choice"
    );
}

/// CR 605.3b + CR 106.7: choosing P1's Island untaps it, taps the Explorers, and adds the one
/// type the Island could produce, at once, with no color prompt.
#[test]
fn benthic_explorers_untaps_the_chosen_land_and_adds_its_mana() {
    let mut t = table();
    activate(&mut t.runner, t.explorers).expect("activates");
    t.runner
        .act(GameAction::SelectCards {
            cards: vec![t.island],
        })
        .expect("chooses the Island");
    assert!(
        !tapped(&t.runner, t.island),
        "the Island was untapped as the cost"
    );
    assert!(tapped(&t.runner, t.explorers));
    assert!(
        tapped(&t.runner, t.mountain),
        "the other opponent's land is untouched"
    );
    assert_eq!(pool(&t.runner, P0), vec![ManaType::Blue]);
    assert!(pool(&t.runner, P1).is_empty());
    assert!(
        t.runner.state().stack.is_empty(),
        "a mana ability uses no stack"
    );
}

/// CR 106.7: "any type that land could produce" offers each type of a land that could
/// produce two, and adds the one chosen.
#[test]
fn benthic_explorers_offers_each_type_the_chosen_land_could_produce() {
    let mut t = table();
    activate(&mut t.runner, t.explorers).expect("activates");
    t.runner
        .act(GameAction::SelectCards {
            cards: vec![t.dual],
        })
        .expect("chooses the dual land");
    let WaitingFor::ChooseManaColor {
        choice: ManaChoicePrompt::SingleColor { options },
        ..
    } = &t.runner.state().waiting_for
    else {
        panic!(
            "expected the type choice, got {:?}",
            t.runner.state().waiting_for
        );
    };
    let mut options = options.clone();
    options.sort();
    let mut expected = vec![ManaType::Blue, ManaType::Black];
    expected.sort();
    assert_eq!(options, expected);
    t.runner
        .act(GameAction::ChooseManaColor {
            choice: ManaChoice::SingleColor(ManaType::Black),
            count: 1,
        })
        .expect("chooses black");
    assert_eq!(pool(&t.runner, P0), vec![ManaType::Black]);
    assert!(!tapped(&t.runner, t.dual));
}

/// CR 118.3: with no tapped land among the opponents', the cost can't be paid, so the
/// ability can't be activated and nothing is tapped.
#[test]
fn benthic_explorers_needs_a_tapped_opponents_land() {
    let mut t = table();
    for land in [t.island, t.mountain, t.dual] {
        t.runner.state_mut().objects.get_mut(&land).unwrap().tapped = false;
    }
    assert!(activate(&mut t.runner, t.explorers).is_err());
    assert!(!tapped(&t.runner, t.explorers));
    assert!(pool(&t.runner, P0).is_empty());
}
