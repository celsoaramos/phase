//! Relatos da mesa de 01/01/2027 (rodada das 22h UTC).

use engine::game::effects::attach::attach_to;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const TRAILBLAZER: &str =
    "Heroic — Whenever you cast a spell that targets this creature, put a +1/+1 counter on it.";
const EXPERIMENT_ONE: &str = "Remove two +1/+1 counters from this creature: Regenerate it.";
const SPY_KIT: &str = "Equipped creature gets +1/+1 and has all names of nonlegendary creature cards in addition to its name.\nEquip {2}";
const PATTERN_MATCHER: &str = "When this creature enters, you may search your library for a card with the same name as another creature you control, reveal it, put it into your hand, then shuffle.";
const ESPER_TERRA: &str = "(As this Saga enters and after your draw step, add a lore counter.)\nI, II, III — Create a token that's a copy of target nonlegendary enchantment you control. It gains haste. If it's a Saga, put up to three lore counters on it. Sacrifice it at the beginning of your next end step.";
const SAGA: &str = "(As this Saga enters and after your draw step, add a lore counter.)\nI — You gain 1 life.\nII — You gain 2 life.\nIII — You gain 4 life.\nIV — You gain 8 life.\nV — You gain 16 life.";
const BILE_BLIGHT: &str =
    "Target creature and all other creatures with the same name as that creature get -3/-3 until end of turn.";

fn counters(runner: &GameRunner, id: ObjectId, kind: &CounterType) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(kind)
        .copied()
        .unwrap_or(0)
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// Relato 950e9e60: o marcador do heroico ia para a Aura na pilha (Dragon Mantle).
#[test]
fn heroic_it_is_the_targeted_creature_not_the_spell() {
    for name in ["Lagonna-Band Trailblazer", "Fabled Hero"] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let hero = scenario
            .add_creature_from_oracle(P0, name, 0, 4, TRAILBLAZER)
            .id();
        let other = scenario.add_vanilla(P0, 2, 2);
        let pump = "Target creature gets +1/+0 until end of turn.";
        let on_hero = scenario
            .add_spell_to_hand_from_oracle(P0, "Brute Strength", true, pump)
            .id();
        let on_other = scenario
            .add_spell_to_hand_from_oracle(P0, "Brute Strength", true, pump)
            .id();
        let mut runner = scenario.build();
        runner.cast(on_hero).target_object(hero).resolve();
        assert_eq!(counters(&runner, hero, &CounterType::Plus1Plus1), 1);
        assert_eq!(counters(&runner, on_hero, &CounterType::Plus1Plus1), 0);
        // Controle: a mágica que mira outra criatura não dispara.
        runner.cast(on_other).target_object(other).resolve();
        assert_eq!(counters(&runner, hero, &CounterType::Plus1Plus1), 1);
    }
}

/// Relato 15f277ae: tirar dois marcadores não criava o escudo de regeneração.
#[test]
fn experiment_one_regenerates_itself() {
    for shield in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let one = scenario
            .add_creature_from_oracle(P0, "Experiment One", 1, 1, EXPERIMENT_ONE)
            .with_plus_counters(3)
            .id();
        let kill = scenario
            .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
            .id();
        let mut runner = scenario.build();
        if shield {
            runner
                .act(GameAction::ActivateAbility {
                    source_id: one,
                    ability_index: 0,
                    payment_mode: CastPaymentMode::Auto,
                })
                .expect("activate");
            let counters_left = counters(&runner, one, &CounterType::Plus1Plus1);
            assert_eq!(counters_left, 1, "{:?}", runner.state().waiting_for);
            runner.advance_until_stack_empty();
        }
        runner.cast(kill).target_object(one).resolve();
        let expected = if shield {
            Zone::Battlefield
        } else {
            Zone::Graveyard
        };
        assert_eq!(zone(&runner, one), expected, "shield: {shield}");
        assert_eq!(runner.state().objects[&one].tapped, shield);
    }
}

/// "Target creature … Regenerate it" segue apontando para o alvo.
#[test]
fn regenerate_it_after_a_target_is_the_target() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_vanilla(P0, 2, 2);
    let save = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Boon of Erebos",
            true,
            "Target creature gets +2/+0 until end of turn. Regenerate it. You lose 2 life.",
        )
        .id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    runner.cast(save).target_object(bear).resolve();
    runner.cast(kill).target_object(bear).resolve();
    assert_eq!(zone(&runner, bear), Zone::Battlefield);
}

/// Conjura o Pattern Matcher com a Spy Kit na criatura `host`, e devolve as
/// cartas do grimório que a busca oferece.
fn pattern_matcher_finds(equipped: bool) -> Vec<String> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P0, "Doomed Artisan", 1, 1).id();
    let kit = scenario
        .add_artifact_from_oracle(P0, "Spy Kit", SPY_KIT)
        .with_subtypes(vec!["Equipment"])
        .id();
    let matcher = scenario
        .add_creature_to_hand_from_oracle(P0, "Pattern Matcher", 3, 3, PATTERN_MATCHER)
        .id();
    scenario.add_creature_to_library_top(P0, "Blightsteel Colossus", 11, 11);
    scenario.add_creature_to_library_top(P0, "Doomed Artisan", 1, 1);
    scenario
        .add_creature_to_library_top(P0, "Venser, Shaper Savant", 2, 2)
        .as_legendary();
    scenario.add_spell_to_library_top(P0, "Eerie Interlude", true);
    let mut runner = scenario.build();
    if equipped {
        attach_to(runner.state_mut(), kit, host);
        engine::game::layers::mark_layers_full(runner.state_mut());
        engine::game::layers::evaluate_layers(runner.state_mut());
        assert_eq!(runner.state().objects[&host].power, Some(2));
    }
    let card_id = runner.state().objects[&matcher].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: matcher,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::SearchChoice { cards, .. } => {
                let mut names: Vec<String> = cards
                    .iter()
                    .map(|id| runner.state().objects[id].name.clone())
                    .collect();
                names.sort();
                return names;
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("search");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the search never opened");
}

/// Relato 6428eb36: com a Spy Kit noutra criatura, a busca acha qualquer criatura
/// não lendária; sem ela, só a de mesmo nome.
#[test]
fn spy_kit_gives_pattern_matcher_every_nonlegendary_creature() {
    assert_eq!(pattern_matcher_finds(false), ["Doomed Artisan"]);
    assert_eq!(
        pattern_matcher_finds(true),
        ["Blightsteel Colossus", "Doomed Artisan"]
    );
}

/// A mesma regra nos "com o mesmo nome que aquela criatura": mirar a equipada
/// alcança as não lendárias, e não a lendária nem a ficha que não é carta.
#[test]
fn spy_kit_spreads_bile_blight_to_nonlegendary_creature_cards() {
    for equipped in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let host = scenario.add_creature(P1, "Doomed Artisan", 5, 5).id();
        let kit = scenario
            .add_artifact_from_oracle(P1, "Spy Kit", SPY_KIT)
            .with_subtypes(vec!["Equipment"])
            .id();
        let bear = scenario.add_creature(P1, "Grizzly Bears", 2, 2).id();
        let legend = scenario
            .add_creature(P1, "Isamaru, Hound of Konda", 2, 2)
            .as_legendary()
            .id();
        let token = scenario.add_creature(P1, "Gnome", 1, 1).id();
        let blight = scenario
            .add_spell_to_hand_from_oracle(P0, "Bile Blight", true, BILE_BLIGHT)
            .id();
        let mut runner = scenario.build();
        runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
        if equipped {
            attach_to(runner.state_mut(), kit, host);
            engine::game::layers::mark_layers_full(runner.state_mut());
            engine::game::layers::evaluate_layers(runner.state_mut());
        }
        runner.cast(blight).target_object(host).resolve();
        let bear_zone = if equipped {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, bear), bear_zone, "equipped: {equipped}");
        assert_eq!(zone(&runner, legend), Zone::Battlefield);
        assert_eq!(zone(&runner, token), Zone::Battlefield);
    }
}

/// Relato 1fb1d865: a Esper Terra punha sempre três marcadores na cópia da Saga;
/// "até três" é escolha de quem controla.
#[test]
fn esper_terra_asks_how_many_lore_counters() {
    for wanted in [0usize, 1, 3] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_library_top(P0, &["Plains"; 8]);
        scenario.with_library_top(P1, &["Plains"; 8]);
        let saga = scenario
            .add_creature(P0, "Test Saga", 0, 0)
            .as_enchantment()
            .with_subtypes(vec!["Saga"])
            .from_oracle_text(SAGA)
            .id();
        let terra = scenario
            .add_spell_to_hand(P0, "Esper Terra", false)
            .as_enchantment()
            .with_subtypes(vec!["Saga"])
            .from_oracle_text(ESPER_TERRA)
            .with_mana_cost(ManaCost::zero())
            .id();
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&terra].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: terra,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast");
        let mut asked = false;
        for _ in 0..60 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::ChooseOneOfBranch {
                    player, branches, ..
                } => {
                    assert_eq!(player, P0);
                    assert_eq!(branches.len(), 4, "0 a 3");
                    asked = true;
                    GameAction::ChooseBranch { index: wanted }
                }
                WaitingFor::Priority { .. } if asked && runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                WaitingFor::TriggerTargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(saga)),
                },
                WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                    order: (0..triggers.len()).collect(),
                },
                other => panic!("unexpected prompt: {other:?}"),
            };
            runner.act(action).expect("the game goes on");
        }
        assert!(
            asked,
            "a pergunta aparece: {:?}",
            runner.state().waiting_for
        );
        let token = *runner
            .state()
            .battlefield
            .iter()
            .find(|id| runner.state().objects[id].is_token)
            .expect("a cópia fica em campo");
        // Um marcador ao entrar (CR 714.3a) e os escolhidos.
        assert_eq!(
            counters(&runner, token, &CounterType::Lore),
            1 + wanted as u32
        );
        assert_eq!(counters(&runner, terra, &CounterType::Lore), 1);
        // "Sacrifice it" continua valendo depois da escolha.
        let turn = runner.state().turn_number;
        for _ in 0..30 {
            if !runner.state().battlefield.contains(&token) {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
        }
        assert!(!runner.state().battlefield.contains(&token));
        assert_eq!(runner.state().turn_number, turn);
        assert_eq!(runner.state().phase, Phase::End);
    }
}

/// Relato e4339c17, motor certo: no cemitério, a Golgari Thug oferece a escavação em
/// vez da compra; no topo do grimório (onde a habilidade dela a pôs), é só a carta comprada.
#[test]
fn golgari_thug_dredges_only_from_the_graveyard() {
    const THUG: &str = "When this creature dies, put target creature card from your graveyard on top of your library.\nDredge 4 (If you would draw a card, you may mill four cards instead. If you do, return this card from your graveyard to your hand.)";
    for in_graveyard in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_library_top(P0, &["Plains"; 10]);
        let thug = if in_graveyard {
            scenario
                .add_creature_to_graveyard(P0, "Golgari Thug", 1, 1)
                .from_oracle_text_with_keywords(&["Dredge"], THUG)
                .id()
        } else {
            scenario
                .add_creature_to_library_top(P0, "Golgari Thug", 1, 1)
                .from_oracle_text_with_keywords(&["Dredge"], THUG)
                .id()
        };
        let draw = scenario
            .add_spell_to_hand_from_oracle(P0, "Reach", true, "Draw a card.")
            .id();
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&draw].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: draw,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast");
        let mut offered = false;
        for _ in 0..10 {
            let action = match runner.state().waiting_for.clone() {
                WaitingFor::ReplacementChoice { .. } => {
                    offered = true;
                    GameAction::ChooseReplacement { index: 0 }
                }
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => panic!("unexpected prompt: {other:?}"),
            };
            runner.act(action).expect("the game goes on");
        }
        assert_eq!(offered, in_graveyard);
        assert_eq!(zone(&runner, thug), Zone::Hand);
    }
}
