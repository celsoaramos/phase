//! Relatos da mesa de 29/12/2026 (rodada das 19h UTC).

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const LUKKA: &str = "[+1]: Exile the top three cards of your library. Creature cards exiled this way gain \"You may cast this card from exile as long as you control a Lukka planeswalker.\"\n[−2]: Exile target creature you control, then reveal cards from the top of your library until you reveal a creature card with greater mana value. Put that card onto the battlefield and the rest on the bottom of your library in a random order.\n[−7]: Each creature you control deals damage equal to its power to each opponent.";
const DINA: &str = "Search your library for a creature card, reveal it, put it into your hand or graveyard, then shuffle.";
const DARK_TUTOR: &str = "Search your library for a card, put it into your hand or graveyard, then shuffle. You lose 3 life.";

fn activate(runner: &mut GameRunner, source: ObjectId, index: usize) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the loyalty ability is activated");
    runner.advance_until_stack_empty();
}

fn can_cast(runner: &GameRunner, id: ObjectId) -> bool {
    legal_actions(runner.state())
        .iter()
        .any(|action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == id))
}

/// Lukka, Coppercoat Outcast +1 (relato 0860f02d): só as criaturas exiladas podem ser
/// conjuradas do exílio, também no turno seguinte, e só com um planeswalker Lukka em campo.
#[test]
fn lukka_lets_the_exiled_creatures_be_cast_from_exile() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::Red);
    }
    scenario.with_library_top(P0, &["Filler", "Filler", "Filler", "Filler", "Filler"]);
    for player in [P1, PlayerId(2)] {
        scenario.with_library_top(player, &["Filler", "Filler", "Filler"]);
    }
    let land = scenario.add_land_to_library_top(P0, "Mountain").id();
    let goblin = scenario
        .add_creature_to_library_top(P0, "Goblin", 1, 1)
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let ogre = scenario
        .add_creature_to_library_top(P0, "Ogre", 3, 3)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let stray = scenario.add_creature_to_exile(P0, "Stray", 1, 1).id();
    let lukka = scenario
        .add_planeswalker_from_oracle(P0, "Lukka, Coppercoat Outcast", "Lukka", 5, LUKKA)
        .id();
    let mut runner = scenario.build();

    activate(&mut runner, lukka, 0);
    for id in [land, goblin, ogre] {
        assert_eq!(runner.state().objects[&id].zone, Zone::Exile);
    }
    assert!(can_cast(&runner, goblin));
    assert!(can_cast(&runner, ogre));
    assert!(!can_cast(&runner, land));
    assert!(!can_cast(&runner, stray), "only the cards exiled this way");

    runner.cast(goblin).resolve();
    assert_eq!(runner.state().objects[&goblin].zone, Zone::Battlefield);

    // A permissão não acaba com o turno (CR 611.2a).
    let turn = runner.state().turn_number;
    for _ in 0..200 {
        let state = runner.state();
        if state.turn_number > turn
            && state.active_player == P0
            && state.phase == Phase::PreCombatMain
        {
            break;
        }
        match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => runner.declare_attackers(&[]).map(|_| ()),
            _ => runner.act(GameAction::PassPriority).map(|_| ()),
        }
        .expect("the turn goes on");
    }
    assert_eq!(runner.state().active_player, P0);
    assert!(can_cast(&runner, ogre), "a later turn still allows it");

    // Sem Lukka em campo, a condição falha.
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), lukka, Zone::Graveyard, &mut events);
    assert!(!can_cast(&runner, ogre));
}

/// Lukka −7 (relato aa3cd7b2): cada criatura causa dano igual ao próprio poder a cada
/// oponente, e a fonte é a criatura (lifelink conta).
#[test]
fn lukka_ultimate_deals_each_creatures_power_to_each_opponent() {
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "Judith", 2, 2);
    scenario.add_creature(P0, "Artist", 3, 2).lifelink();
    scenario.add_creature(P0, "Wall", 0, 4);
    scenario.add_creature(P1, "Theirs", 5, 5);
    let lukka = scenario
        .add_planeswalker_from_oracle(P0, "Lukka, Coppercoat Outcast", "Lukka", 7, LUKKA)
        .id();
    let mut runner = scenario.build();
    let before = [P0, P1, p2].map(|p| runner.life(p));

    activate(&mut runner, lukka, 2);

    assert_eq!(runner.life(P1), before[1] - 5);
    assert_eq!(runner.life(p2), before[2] - 5);
    assert_eq!(
        runner.life(P0),
        before[0] + 6,
        "3 lifelink to each opponent"
    );
}

fn choose_delivery(text: &str, name: &str, index: usize, zone: Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    let bear = scenario.add_creature_to_library_top(P0, "Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, name, true, text)
        .id();
    let mut runner = scenario.build();
    let life = runner.life(P0);

    runner.act(cast(&runner, spell)).expect("the tutor is cast");
    for _ in 0..12 {
        let action = match &runner.state().waiting_for {
            WaitingFor::SearchChoice { .. } => GameAction::SelectCards { cards: vec![bear] },
            WaitingFor::ChooseOneOfBranch {
                branches,
                branch_descriptions,
                ..
            } => {
                assert_eq!(branches.len(), 2);
                assert_eq!(
                    branch_descriptions,
                    &["Put it into your hand", "Put it into your graveyard"]
                );
                GameAction::ChooseBranch { index }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("the tutor resolves");
    }

    assert_eq!(runner.state().objects[&bear].zone, zone);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    if name == "Dark Tutor" {
        assert_eq!(runner.life(P0), life - 3, "the life loss still follows");
    }
}

fn cast(runner: &GameRunner, spell: ObjectId) -> GameAction {
    legal_actions(runner.state())
        .into_iter()
        .find(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == spell))
        .expect("the spell can be cast")
}

/// Dina's Guidance (relato cdd63afb) e Dark Tutor: quem procura escolhe entre a mão e o
/// cemitério depois de achar o card.
#[test]
fn a_tutor_to_hand_or_graveyard_asks_where_the_card_goes() {
    for (name, text) in [("Dina's Guidance", DINA), ("Dark Tutor", DARK_TUTOR)] {
        choose_delivery(text, name, 0, Zone::Hand);
        choose_delivery(text, name, 1, Zone::Graveyard);
    }
}

/// Procura que não acha nada não pergunta para onde o card vai.
#[test]
fn a_failed_search_offers_no_delivery_choice() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature_to_library_top(P0, "Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Dina's Guidance", true, DINA)
        .id();
    let mut runner = scenario.build();
    runner.act(cast(&runner, spell)).expect("the tutor is cast");
    for _ in 0..12 {
        let action = match &runner.state().waiting_for {
            WaitingFor::SearchChoice { .. } => GameAction::SelectCards { cards: vec![] },
            WaitingFor::ChooseOneOfBranch { .. } => panic!("nothing was found"),
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("the tutor resolves");
    }
    assert_eq!(runner.state().objects[&bear].zone, Zone::Library);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
}

/// Convoke (relato b7cc7eb4): cada criatura virada paga um mana do custo (CR 702.51a), e
/// depois de coberto o custo nenhuma outra é oferecida.
#[test]
fn convoke_stops_offering_creatures_once_the_cost_is_covered() {
    use engine::types::mana::{ManaCostShard, ManaType};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let goblins: Vec<ObjectId> = (0..9)
        .map(|_| {
            scenario
                .add_creature(P0, "Goblin", 1, 1)
                .with_color(vec![ManaColor::Red])
                .id()
        })
        .collect();
    let inferno = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Collective Inferno", "Convoke")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red, ManaCostShard::Red],
            generic: 3,
        })
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&inferno].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: inferno,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Manual,
        })
        .expect("nine red creatures can pay {3}{R}{R}");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::ManaPayment { .. }
    ));
    let taps = |runner: &GameRunner| {
        legal_actions(runner.state())
            .into_iter()
            .filter(|a| matches!(a, GameAction::TapForConvoke { .. }))
            .count()
    };
    let colors = [
        ManaType::Colorless,
        ManaType::Red,
        ManaType::Colorless,
        ManaType::Red,
        ManaType::Colorless,
    ];
    for (goblin, mana_type) in goblins.iter().zip(colors) {
        assert!(taps(&runner) > 0);
        runner
            .act(GameAction::TapForConvoke {
                object_id: *goblin,
                mana_type,
            })
            .expect("the cost still has that mana");
    }
    assert_eq!(taps(&runner), 0, "the cost is covered");
    // Um toque a mais, mandado fora da lista, é aceito e desvira quando o custo é pago.
    runner
        .act(GameAction::TapForConvoke {
            object_id: goblins[8],
            mana_type: ManaType::Red,
        })
        .expect("a surplus tap is legal");
    runner.act(GameAction::PassPriority).expect("it is paid");
    let tapped = goblins
        .iter()
        .filter(|id| runner.state().objects[id].tapped)
        .count();
    assert_eq!(tapped, 5);
    assert!(!runner.state().objects[&goblins[8]].tapped);
}

/// Prosper, Tome-Bound com Decadent Dragon no exílio (relato 5ee2e8c9): "you may play that
/// card" deixa conjurar a Aventura, Expensive Taste {2}{B}, mesmo sem mana para o Dragão
/// {2}{R}{R}. Depois da Aventura, do exílio só sai o Dragão (CR 715.3d).
#[test]
fn a_card_playable_from_exile_can_be_cast_as_its_adventure() {
    use engine::game::scenario_db::GameScenarioDbExt;
    use engine::types::mana::{ManaType, ManaUnit};
    let Some(db) = crate::support::shared_card_db() else {
        return;
    };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    scenario.with_library_top(P1, &["Filler", "Filler", "Filler", "Filler"]);
    let dragon = scenario.add_real_card(P0, "Decadent Dragon", Zone::Library, db);
    let impulse = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Impulse Draw",
            false,
            "Exile the top card of your library. Until the end of your next turn, you may play that card.",
        )
        .id();
    let mut runner = scenario.build();
    let library = &mut runner
        .state_mut()
        .players
        .iter_mut()
        .find(|p| p.id == P0)
        .expect("P0")
        .library;
    library.retain(|id| *id != dragon);
    library.insert(0, dragon);
    runner.cast(impulse).resolve();
    assert_eq!(runner.state().objects[&dragon].zone, Zone::Exile);
    let fill = |runner: &mut GameRunner, mana: &[ManaType]| {
        for color in mana {
            let unit = ManaUnit::new(*color, ObjectId(0), false, vec![]);
            let _ = runner.state_mut().add_mana_to_pool(P0, unit);
        }
    };
    let (b, c, r) = (ManaType::Black, ManaType::Colorless, ManaType::Red);

    assert!(!can_cast(&runner, dragon), "no mana for either face");
    fill(&mut runner, &[c, c, b]);
    assert!(can_cast(&runner, dragon));
    let action = cast(&runner, dragon);
    runner.act(action).expect("the cast is offered");
    if matches!(runner.state().waiting_for, WaitingFor::CastOffer { .. }) {
        assert!(!legal_actions(runner.state())
            .iter()
            .any(|a| matches!(a, GameAction::ChooseAdventureFace { creature: true })));
        runner
            .act(GameAction::ChooseAdventureFace { creature: false })
            .expect("the Adventure is castable");
    }
    for _ in 0..12 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P1)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("Expensive Taste resolves");
    }
    let exiled = |runner: &GameRunner, player| {
        let objects = runner.state().objects.values();
        objects
            .filter(|o| o.zone == Zone::Exile && o.owner == player)
            .count()
    };
    assert_eq!(exiled(&runner, P1), 2, "the top two cards of the opponent");
    assert_eq!(runner.state().objects[&dragon].zone, Zone::Exile);

    fill(&mut runner, &[c, c, b]);
    assert!(!can_cast(&runner, dragon), "the Adventure is over");
    fill(&mut runner, &[r, r]);
    assert!(can_cast(&runner, dragon), "the Dragon is castable");
}
