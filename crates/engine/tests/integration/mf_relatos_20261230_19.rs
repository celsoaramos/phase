//! Relatos da mesa de 30/12/2026 (rodada das 19h UTC).

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const DAMOCLES_BASE: &str = "Flying, deathtouch\nWhenever Damocles Base deals combat damage to a player, that player faces a villainous choice — They sacrifice a nontoken creature of their choice, or they lose 2 life and you draw two cards.";
const FINALE: &str = "Search your library and/or graveyard for a creature card with mana value X or less and put it onto the battlefield. If you search your library this way, shuffle. If X is 10 or more, creatures you control get +X/+X and gain haste until end of turn.";
const KANG_PRIME: &str = "Flying\nWhenever Kang Prime enters or attacks, exile cards from the top of your library until you exile a nonland card. Put two time counters on that card. If it doesn't have suspend, it gains suspend. (At the beginning of your upkeep, remove a time counter. When the last is removed, you may cast it without paying its mana cost. If it's a creature, it has haste.)";

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// Ataca com a Damocles Base e devolve o jogo parado na escolha vilanesca.
fn damocles_connects() -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let base = scenario
        .add_creature_from_oracle(P0, "Damocles Base, Sword of Kang", 5, 5, DAMOCLES_BASE)
        .id();
    let victim = scenario.add_creature(P1, "Grizzly Bears", 2, 2).id();
    // Do lado do dono da Base: não pode ser oferecida nem sacrificada.
    let own = scenario.add_creature(P0, "Runeclaw Bear", 2, 2).id();
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(base, engine::game::combat::AttackTarget::Player(P1))])
        .expect("the attack is legal");
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseOneOfBranch { player, .. } => {
                assert_eq!(player, P1, "the damaged player chooses");
                return (runner, victim, own);
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            WaitingFor::Priority { .. } => runner.pass_both_players(),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!(
        "Damocles Base never asked for the villainous choice; life {}",
        runner.life(P1)
    );
}

/// Relato d30674a2: a Damocles Base causava o dano e nada acontecia. "That player" é o
/// jogador que sofreu o dano (CR 603.2, CR 701.55a).
#[test]
fn damocles_base_damaged_player_may_sacrifice() {
    let (mut runner, victim, own) = damocles_connects();
    let hand = runner.state().players[0].hand.len();
    runner
        .act(GameAction::ChooseBranch { index: 0 })
        .expect("the first option");
    if let WaitingFor::EffectZoneChoice { player, .. } = &runner.state().waiting_for {
        assert_eq!(*player, P1);
        runner
            .act(GameAction::SelectCards {
                cards: vec![victim],
            })
            .expect("the sacrifice");
    }
    assert_eq!(zone(&runner, victim), Zone::Graveyard);
    assert_eq!(zone(&runner, own), Zone::Battlefield);
    assert_eq!(runner.life(P1), 15);
    assert_eq!(runner.state().players[0].hand.len(), hand);
}

#[test]
fn damocles_base_damaged_player_may_lose_life_and_the_owner_draws() {
    let (mut runner, victim, _) = damocles_connects();
    let hand = runner.state().players[0].hand.len();
    runner
        .act(GameAction::ChooseBranch { index: 1 })
        .expect("the second option");
    assert_eq!(zone(&runner, victim), Zone::Battlefield);
    assert_eq!(runner.life(P1), 13);
    assert_eq!(runner.state().players[0].hand.len(), hand + 2);
}

/// Conjura Finale of Devastation com X e responde até a busca abrir.
fn finale(x: u32, branch: usize) -> (GameRunner, ObjectId, ObjectId, ObjectId, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let attacker = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Finale of Devastation", false, FINALE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Green, ManaCostShard::Green],
            generic: 0,
        })
        .id();
    let in_library = scenario
        .add_creature_to_library_top(P0, "Hill Giant", 3, 3)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let in_graveyard = scenario
        .add_creature_to_graveyard(P0, "Craw Wurm", 6, 4)
        .with_mana_cost(ManaCost::generic(6))
        .id();
    scenario.with_mana_pool(
        P0,
        (0..x + 2)
            .map(|_| ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
    for _ in 0..20 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::ChooseOneOfBranch { .. } => GameAction::ChooseBranch { index: branch },
            WaitingFor::SearchChoice { cards, .. } => {
                return (runner, attacker, in_library, in_graveyard, cards)
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            other => panic!("Finale of Devastation asked for no card: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("the search never opened");
}

/// Relato fb53b9b6: com X = 10 a busca não oferecia carta nenhuma, porque a opção "grimório
/// e cemitério" ou "só cemitério" perdia o X anunciado (CR 107.3a).
#[test]
fn finale_of_devastation_searches_with_the_announced_x() {
    let (mut runner, attacker, in_library, in_graveyard, cards) = finale(10, 0);
    assert!(
        cards.contains(&in_library) && cards.contains(&in_graveyard),
        "{cards:?}"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![in_library],
        })
        .expect("the found creature");
    assert_eq!(zone(&runner, in_library), Zone::Battlefield);
    let bear = &runner.state().objects[&attacker];
    assert_eq!((bear.power, bear.toughness), (Some(12), Some(12)));
}

/// O X limita o valor de mana: com X = 5 o de custo 6 fica de fora, e não há bônus.
#[test]
fn finale_of_devastation_with_a_smaller_x_leaves_the_bigger_card_out() {
    let (mut runner, attacker, in_library, in_graveyard, cards) = finale(5, 0);
    assert!(cards.contains(&in_library), "{cards:?}");
    assert!(!cards.contains(&in_graveyard), "{cards:?}");
    runner
        .act(GameAction::SelectCards {
            cards: vec![in_library],
        })
        .expect("the found creature");
    assert_eq!(runner.state().objects[&attacker].power, Some(2));
}

#[test]
fn finale_of_devastation_may_search_only_the_graveyard() {
    let (_, _, in_library, in_graveyard, cards) = finale(6, 1);
    assert_eq!(cards, vec![in_graveyard], "not {in_library:?}");
}

/// Relato c6256165 (motor certo): o ataque da Kang Prime exila até uma não-terreno, põe dois
/// marcadores de tempo e dá suspender; a carta é conjurada quando o último sai (CR 702.62a).
#[test]
fn kang_prime_suspends_and_the_card_is_cast_two_upkeeps_later() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let kang = scenario
        .add_creature_from_oracle(P0, "Kang Prime", 3, 5, KANG_PRIME)
        .id();
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    let giant = scenario
        .add_creature_to_library_top(P0, "Hill Giant", 3, 3)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let land = scenario.add_land_to_library_top(P0, "Swamp").id();
    let mut runner = scenario.build();
    let attack_turn = runner.state().turn_number;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(kang, engine::game::combat::AttackTarget::Player(P1))])
        .expect("the attack is legal");
    runner.advance_until_stack_empty();
    assert_eq!(zone(&runner, land), Zone::Exile);
    assert_eq!(zone(&runner, giant), Zone::Exile);
    assert_eq!(
        runner.state().objects[&giant]
            .counters
            .values()
            .sum::<u32>(),
        2
    );
    for _ in 0..200 {
        if zone(&runner, giant) != Zone::Exile && runner.state().stack.is_empty() {
            break;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            _ => legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("an answer"),
        };
        runner.act(action).expect("legal");
    }
    assert_eq!(zone(&runner, giant), Zone::Battlefield);
    assert_eq!(
        runner.state().turn_number,
        attack_turn + 4,
        "two of its owner's upkeeps later"
    );
}
