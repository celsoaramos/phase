//! Cobertura de cartas, 01/01/2027: cópias por alvo possível, contagens que encerram o jogo, trocas
//! de tipo e de texto, treinos, votos dirigidos, compras de reciclar trocadas e ataques medidos.

use engine::game::combat::AttackTarget;
use engine::game::deck_loading::DeckEntry;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::turn_control::authorized_submitter_for_player;
use engine::types::ability::TargetRef;
use engine::types::actions::{CastChoice, GameAction, OutsideGameSelection, UnlessCostBranch};
use engine::types::card::CardFace;
use engine::types::card_type::{CardType, CoreType};
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;

use engine::types::game_state::{CastPaymentMode, PlayerDeckPool, WaitingFor};
use engine::types::identifiers::ObjectId;

use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

/// Joga até `done`, sem atacar nem bloquear, com respostas próprias para os outros pedidos.
fn play_until(
    runner: &mut GameRunner,
    done: impl Fn(&GameRunner) -> bool,
    mut answer: impl FnMut(&GameRunner) -> Option<GameAction>,
) {
    for _ in 0..400 {
        if done(runner) {
            return;
        }
        let action = answer(runner).unwrap_or_else(|| match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        });
        runner.act(action).expect("legal");
    }
    panic!("never got there");
}

fn quiet(runner: &GameRunner) -> bool {
    matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && runner.state().stack.is_empty()
}

/// Chega à fase `phase` do turno de `player`, com a pilha já resolvida.
fn at(player: PlayerId, phase: Phase) -> impl Fn(&GameRunner) -> bool {
    move |runner| {
        quiet(runner) && runner.state().active_player == player && runner.state().phase == phase
    }
}

fn settle(runner: &mut GameRunner, answer: impl FnMut(&GameRunner) -> Option<GameAction>) {
    play_until(runner, quiet, answer);
}

fn libraries(scenario: &mut GameScenario, players: &[PlayerId]) {
    for player in players {
        for index in 0..12 {
            scenario.add_card_to_library_top(*player, &format!("Quiet Card {index}"));
        }
    }
}

fn counters(runner: &GameRunner, id: ObjectId, kind: &CounterType) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(kind)
        .copied()
        .unwrap_or(0)
}

fn colorless(amount: usize) -> Vec<ManaUnit> {
    pool(ManaType::Colorless, amount)
}

fn pool(color: ManaType, amount: usize) -> Vec<ManaUnit> {
    (0..amount)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("casts");
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// Conjura escolhendo os alvos dados, na ordem.
fn cast_at(runner: &mut GameRunner, spell: ObjectId, targets: &[TargetRef]) {
    cast(runner, spell);
    let mut targets = targets.iter();
    settle(runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: Some(targets.next().expect("one more target").clone()),
        }),
        WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
        _ => None,
    });
}

fn mana(generic: u32, shards: Vec<ManaCostShard>) -> ManaCost {
    ManaCost::Cost { generic, shards }
}

fn activate(runner: &mut GameRunner, source: ObjectId, index: usize) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

fn accept() -> Option<GameAction> {
    Some(GameAction::DecideOptionalEffect { accept: true })
}

fn aim(target: TargetRef) -> Option<GameAction> {
    Some(GameAction::ChooseTarget {
        target: Some(target),
    })
}

fn to_attack(runner: &mut GameRunner, player: PlayerId) {
    play_until(
        runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::DeclareAttackers { player: p, .. } if p == player),
        |_| None,
    );
}

fn attack(runner: &mut GameRunner, attacks: Vec<(ObjectId, AttackTarget)>) {
    runner
        .act(GameAction::DeclareAttackers {
            attacks,
            bands: vec![],
        })
        .expect("declares");
}

fn give(runner: &mut GameRunner, player: PlayerId, mana: Vec<ManaUnit>) {
    for unit in mana {
        runner.state_mut().players[usize::from(player.0)]
            .mana_pool
            .add(unit);
    }
}

fn names(runner: &GameRunner, player: PlayerId, zone: Zone) -> Vec<String> {
    let mut names: Vec<String> = runner
        .state()
        .objects
        .values()
        .filter(|object| object.zone == zone && object.owner == player)
        .map(|object| object.name.clone())
        .collect();
    names.sort();
    names
}

/// Um Saga com `lore` marcadores, já em jogo.
fn saga(scenario: &mut GameScenario, name: &str, text: &str, lore: u32) -> ObjectId {
    let saga = scenario
        .add_enchantment_from_oracle(P0, name, "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(text)
        .id();
    scenario.with_counter(saga, CounterType::Lore, lore);
    saga
}

/// CR 714.3c: o próximo capítulo entra na pilha no início da fase principal de quem controla.
fn to_the_next_chapter(runner: &mut GameRunner) {
    let turn = runner.state().turn_number;
    play_until(
        runner,
        |runner| {
            runner.state().turn_number > turn
                && runner.state().active_player == P0
                && runner.state().phase == Phase::PreCombatMain
                && !runner.state().stack.is_empty()
        },
        |_| None,
    );
}

fn choose(choice: &str) -> Option<GameAction> {
    Some(GameAction::ChooseOption {
        choice: choice.to_string(),
    })
}

fn stats(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let object = &runner.state().objects[&id];
    (object.power, object.toughness)
}

// ---------------------------------------------------------------------------
// Ink-Treader Nephilim
// ---------------------------------------------------------------------------

const INK_TREADER: &str = "Whenever a player casts an instant or sorcery spell, if that spell targets only this creature, copy the spell for each other creature that spell could target. Each copy targets a different one of those creatures.";

/// CR 707.10: cópia para cada outra criatura que a mágica poderia ter como alvo, de qualquer
/// jogador e conjurada por qualquer jogador; com outro alvo, nada.
#[test]
fn ink_treader_spreads_a_spell_to_every_creature() {
    for (caster, on_treader) in [(P0, true), (P1, true), (P0, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let treader = scenario
            .add_creature(P0, "Ink-Treader Nephilim", 3, 3)
            .from_oracle_text(INK_TREADER)
            .id();
        let others = [(P0, "Quiet Elk"), (P1, "Quiet Ox"), (P2, "Quiet Fox")]
            .map(|(player, name)| scenario.add_creature(player, name, 1, 1).id());
        let spell = scenario
            .add_spell_to_hand_from_oracle(
                caster,
                "Quiet Growth",
                true,
                "Target creature gets +2/+2 until end of turn.",
            )
            .id();
        let mut runner = scenario.build();
        while runner.state().priority_player != caster {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        let target = if on_treader { treader } else { others[0] };
        cast_at(&mut runner, spell, &[TargetRef::Object(target)]);
        assert_eq!(
            stats(&runner, treader),
            if on_treader {
                (Some(5), Some(5))
            } else {
                (Some(3), Some(3))
            }
        );
        for (index, other) in others.iter().enumerate() {
            let grown = on_treader || index == 0;
            let size = if grown { Some(3) } else { Some(1) };
            assert_eq!(stats(&runner, *other), (size, size), "{caster:?} {index}");
        }
    }
}

// ---------------------------------------------------------------------------
// Celestial Convergence
// ---------------------------------------------------------------------------

const CONVERGENCE: &str = "This enchantment enters with seven omen counters on it.\nAt the beginning of your upkeep, remove an omen counter from this enchantment. If there are no omen counters on this enchantment, the player with the highest life total wins the game. If two or more players are tied for highest life total, the game is a draw.";

/// CR 104.2b + CR 104.4c: no último marcador, quem tem mais vida vence; com empate, o jogo empata;
/// com marcadores sobrando, nada acontece.
#[test]
fn celestial_convergence_ends_the_game_by_life() {
    for (omens, lives, winner) in [
        (1, [10, 30, 20], Some(Some(P1))),
        (1, [30, 30, 20], Some(None)),
        (1, [30, 20, 20], Some(Some(P0))),
        (2, [10, 30, 20], None),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::End);
        libraries(&mut scenario, &[P0, P1, P2]);
        let convergence = scenario
            .add_enchantment_from_oracle(P0, "Celestial Convergence", CONVERGENCE)
            .id();
        let omen = CounterType::Generic("omen".to_string());
        scenario.with_counter(convergence, omen.clone(), omens);
        for (player, life) in [P0, P1, P2].into_iter().zip(lives) {
            scenario.with_life(player, life);
        }
        let mut runner = scenario.build();
        let over = |runner: &GameRunner| match &runner.state().waiting_for {
            WaitingFor::GameOver { winner } => Some(*winner),
            _ => None,
        };
        play_until(
            &mut runner,
            |runner| {
                over(runner).is_some()
                    || (runner.state().turn_number > 2
                        && runner.state().active_player == P0
                        && runner.state().phase == Phase::Draw)
            },
            |_| None,
        );
        assert_eq!(over(&runner), winner, "{omens} {lives:?}");
        if winner.is_none() {
            assert_eq!(counters(&runner, convergence, &omen), omens - 1);
        }
    }
}

// ---------------------------------------------------------------------------
// Sphere of Annihilation
// ---------------------------------------------------------------------------

const SPHERE: &str = "This artifact enters with X void counters on it.\nAt the beginning of your upkeep, exile this artifact, all creatures and planeswalkers with mana value less than or equal to the number of void counters on it, and all creature and planeswalker cards in graveyards with mana value less than or equal to the number of void counters on it.";

/// CR 608.2f: campo e cemitérios de todos, medidos pelos marcadores, e a própria Esfera.
#[test]
fn sphere_of_annihilation_sweeps_battlefield_and_graveyards() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::End);
    libraries(&mut scenario, &[P0, P1, P2]);
    let sphere = scenario
        .add_artifact_from_oracle(P0, "Sphere of Annihilation", SPHERE)
        .id();
    scenario.with_counter(sphere, CounterType::Generic("void".to_string()), 2);
    let small = [P0, P1, P2].map(|player| {
        scenario
            .add_creature(player, "Quiet Elk", 1, 1)
            .with_mana_cost(mana(2, vec![]))
            .id()
    });
    let big = scenario
        .add_creature(P1, "Quiet Giant", 5, 5)
        .with_mana_cost(mana(3, vec![]))
        .id();
    let buried = scenario
        .add_creature_to_graveyard(P2, "Quiet Shade", 1, 1)
        .with_mana_cost(mana(1, vec![]))
        .id();
    let buried_big = scenario
        .add_creature_to_graveyard(P0, "Quiet Hulk", 6, 6)
        .with_mana_cost(mana(6, vec![]))
        .id();
    let spell = scenario
        .add_spell_to_graveyard(P1, "Quiet Word", true)
        .with_mana_cost(mana(1, vec![]))
        .id();
    let trinket = scenario
        .add_artifact_from_oracle(P1, "Quiet Trinket", "")
        .id();
    let mut runner = scenario.build();
    play_until(
        &mut runner,
        |runner| {
            quiet(runner)
                && runner.state().turn_number > 2
                && runner.state().active_player == P0
                && runner.state().phase == Phase::Upkeep
        },
        |_| None,
    );
    for id in [sphere, small[0], small[1], small[2], buried] {
        assert_eq!(zone(&runner, id), Zone::Exile);
    }
    for (id, stays) in [
        (big, Zone::Battlefield),
        (trinket, Zone::Battlefield),
        (buried_big, Zone::Graveyard),
        (spell, Zone::Graveyard),
    ] {
        assert_eq!(zone(&runner, id), stays);
    }
}

// ---------------------------------------------------------------------------
// Medomai's Prophecy
// ---------------------------------------------------------------------------

const PROPHECY: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI — Scry 2.\nII — Choose a card name.\nIII — When you cast a spell with the chosen name for the first time this turn, draw two cards.\nIV — Look at the top card of each player's library.";

/// CR 603.7b: o capítulo III espera a primeira mágica com o nome escolhido no II, uma vez só; o IV
/// mostra a quem controla o topo de todos os grimórios.
#[test]
fn medomais_prophecy_foresees_a_name() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::End);
    libraries(&mut scenario, &[P0, P1, P2]);
    saga(&mut scenario, "Medomai's Prophecy", PROPHECY, 1);
    let spells = ["Quiet Omen", "Quiet Omen", "Loud Omen"].map(|name| {
        scenario
            .add_spell_to_hand_from_oracle(P0, name, true, "You gain 1 life.")
            .id()
    });
    let mut runner = scenario.build();
    runner.state_mut().all_card_names = ["Quiet Omen", "Loud Omen"]
        .map(String::from)
        .to_vec()
        .into();
    let naming = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::NamedChoice { .. } => choose("Quiet Omen"),
        _ => None,
    };
    to_the_next_chapter(&mut runner);
    settle(&mut runner, naming);
    to_the_next_chapter(&mut runner);
    settle(&mut runner, |_| None);
    let hand = |runner: &GameRunner| names(runner, P0, Zone::Hand).len();
    let held = hand(&runner);
    for (spell, drawn) in [(spells[2], 0), (spells[0], 2), (spells[1], 2)] {
        let before = hand(&runner);
        cast(&mut runner, spell);
        settle(&mut runner, |_| None);
        let after = hand(&runner);
        let extra = if spell == spells[0] { 2 } else { 0 };
        assert_eq!(after, before - 1 + extra, "{drawn}");
    }
    assert_eq!(hand(&runner), held - 3 + 2);
    to_the_next_chapter(&mut runner);
    settle(&mut runner, |_| None);
    let tops = [P0, P1, P2].map(|player| runner.state().library_of(player)[0]);
    assert_eq!(runner.state().private_look_ids, tops);
    assert_eq!(runner.state().private_look_player, Some(P0));
}

/// O mesmo olhar em Case the Joint, que antes via só um grimório.
#[test]
fn case_the_joint_looks_at_every_library() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Case the Joint",
            true,
            "Draw two cards, then look at the top card of each player's library.",
        )
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, spell);
    settle(&mut runner, |_| None);
    let tops = [P0, P1, P2].map(|player| runner.state().library_of(player)[0]);
    assert_eq!(runner.state().private_look_ids, tops);
    assert_eq!(names(&runner, P0, Zone::Hand).len(), 2);
}

// ---------------------------------------------------------------------------
// Long List of the Ents
// ---------------------------------------------------------------------------

const LONG_LIST: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after VI.)\nI, II, III, IV, V, VI — Note a creature type that hasn't been noted for this Saga. When you next cast a creature spell of that type this turn, that creature enters with an additional +1/+1 counter on it.";

/// CR 607.2d + CR 614.1c: o tipo anotado em cada capítulo não se repete, e só a próxima criatura
/// desse tipo entra com o marcador.
#[test]
fn long_list_of_the_ents_notes_a_new_type_each_chapter() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::End);
    libraries(&mut scenario, &[P0, P1, P2]);
    saga(&mut scenario, "Long List of the Ents", LONG_LIST, 1);
    let bodies = ["Elf", "Elf", "Bear"].map(|kind| {
        scenario
            .add_creature_to_hand(P0, &format!("Quiet {kind}"), 1, 1)
            .with_subtypes(vec![kind])
            .id()
    });
    let mut runner = scenario.build();
    runner.state_mut().all_creature_types = ["Bear", "Elf", "Wall"].map(String::from).to_vec();
    for (noted, left) in [("Elf", 3), ("Bear", 2)] {
        to_the_next_chapter(&mut runner);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { options, .. } => {
                assert_eq!(options.len(), left, "{options:?}");
                choose(noted)
            }
            _ => None,
        });
        let cast_now: &[(usize, u32)] = if noted == "Elf" {
            &[(0, 1), (1, 0)]
        } else {
            &[(2, 1)]
        };
        for (index, grown) in cast_now {
            cast(&mut runner, bodies[*index]);
            settle(&mut runner, |_| None);
            assert_eq!(
                counters(&runner, bodies[*index], &CounterType::Plus1Plus1),
                *grown,
                "{noted} {index}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Phosphorescent Feast
// ---------------------------------------------------------------------------

const FEAST: &str = "Chroma — Reveal any number of cards in your hand. You gain 2 life for each green mana symbol in those cards' mana costs.";

/// CR 107.4e: os símbolos verdes das cartas reveladas, com os híbridos contados.
#[test]
fn phosphorescent_feast_counts_green_symbols() {
    use ManaCostShard::{Blue, Green, GreenWhite};
    for (shown, life) in [(vec![0, 1], 8), (vec![1, 2], 2), (vec![], 0)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let cards = [
            vec![Green, Green, Green],
            vec![GreenWhite, Blue],
            vec![Blue, Blue],
        ]
        .map(|shards| {
            scenario
                .add_creature_to_hand(P0, "Quiet Bloom", 1, 1)
                .with_mana_cost(mana(1, shards))
                .id()
        });
        let feast = scenario
            .add_spell_to_hand_from_oracle(P0, "Phosphorescent Feast", false, FEAST)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, feast);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => None,
            _ => Some(GameAction::SelectCards {
                cards: shown.iter().map(|index| cards[*index]).collect(),
            }),
        });
        assert_eq!(runner.life(P0), 20 + life, "{shown:?}");
    }
}

// ---------------------------------------------------------------------------
// Flying Drone
// ---------------------------------------------------------------------------

const DRONE: &str = "Flying, vigilance\n{1}{U}, {T}: Draw a card, then discard a card. This ability costs {1}{U} less to activate if another creature with flying entered the battlefield under your control this turn.";

/// CR 118.7c: o desconto cancela o azul e o genérico; só vale para criatura com voar, sua e deste
/// turno.
#[test]
fn flying_drone_is_free_after_another_flyer() {
    for (player, flies, pool_size, legal) in [
        (P0, true, 0, true),
        (P0, false, 0, false),
        (P1, true, 0, false),
        (P0, false, 2, true),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let drone = scenario
            .add_creature(P0, "Flying Drone", 1, 2)
            .from_oracle_text_with_keywords(&["flying", "vigilance"], DRONE)
            .id();
        let mut arrival = scenario.add_creature_to_hand(player, "Quiet Crow", 1, 1);
        if flies {
            arrival.flying();
        }
        arrival.flash();
        let arrival = arrival.id();
        scenario.with_mana_pool(P0, pool(ManaType::Blue, pool_size));
        let mut runner = scenario.build();
        while runner.state().priority_player != player {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        cast(&mut runner, arrival);
        settle(&mut runner, |_| None);
        assert_eq!(zone(&runner, arrival), Zone::Battlefield);
        assert_eq!(activate(&mut runner, drone, 0), legal, "{player:?} {flies}");
    }
}

// ---------------------------------------------------------------------------
// Creepy Puppeteer
// ---------------------------------------------------------------------------

const PUPPETEER: &str = "Haste\nWhenever this creature attacks, if you attacked with exactly one other creature this combat, you may have that creature's base power and toughness become 4/3 until end of turn.";

/// CR 508.1a + CR 603.4: só com exatamente um companheiro de ataque, e é ele quem vira 4/3.
#[test]
fn creepy_puppeteer_dresses_its_only_companion() {
    for (companions, accepts) in [(0, true), (1, true), (1, false), (2, true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let puppeteer = scenario
            .add_creature(P0, "Creepy Puppeteer", 4, 3)
            .from_oracle_text_with_keywords(&["haste"], PUPPETEER)
            .id();
        let others =
            ["Quiet Elk", "Quiet Ox"].map(|name| scenario.add_creature(P0, name, 1, 1).id());
        let mut runner = scenario.build();
        to_attack(&mut runner, P0);
        let mut attacks = vec![(puppeteer, AttackTarget::Player(P1))];
        attacks.extend(
            others
                .iter()
                .take(companions)
                .map(|id| (*id, AttackTarget::Player(P2))),
        );
        attack(&mut runner, attacks);
        let mut offered = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                offered += 1;
                Some(GameAction::DecideOptionalEffect { accept: accepts })
            }
            _ => None,
        });
        assert_eq!(offered, usize::from(companions == 1));
        let dressed = companions == 1 && accepts;
        let size = if dressed {
            (Some(4), Some(3))
        } else {
            (Some(1), Some(1))
        };
        assert_eq!(stats(&runner, others[0]), size, "{companions}");
        assert_eq!(stats(&runner, others[1]), (Some(1), Some(1)));
        assert_eq!(stats(&runner, puppeteer), (Some(4), Some(3)));
    }
}

// ---------------------------------------------------------------------------
// Savior of Ollenbock
// ---------------------------------------------------------------------------

const SAVIOR: &str = "Training (Whenever this creature attacks with another creature with greater power, put a +1/+1 counter on this creature.)\nWhenever this creature trains, exile up to one other target creature from the battlefield or creature card from a graveyard.\nWhen this creature leaves the battlefield, put the exiled cards onto the battlefield under their owners' control.";

/// CR 702.149c: treinar é o marcador posto pela habilidade de treinamento. Exila do campo ou do
/// cemitério, uma vez por treino, e tudo volta quando a criatura sai.
#[test]
fn savior_of_ollenbock_holds_what_it_exiled() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let savior = scenario
        .add_creature(P0, "Savior of Ollenbock", 1, 2)
        .from_oracle_text_with_keywords(&["training"], SAVIOR)
        .id();
    let mentor = scenario.add_creature(P0, "Quiet Giant", 6, 6).id();
    let walker = scenario.add_creature(P1, "Quiet Elk", 2, 2).id();
    let buried = scenario
        .add_creature_to_graveyard(P2, "Quiet Shade", 3, 3)
        .id();
    let growth = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Quiet Growth",
            true,
            "Put a +1/+1 counter on target creature.",
        )
        .id();
    let removal = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet End", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    // Um marcador de outra origem não é treino.
    cast_at(&mut runner, growth, &[TargetRef::Object(savior)]);
    assert_eq!(zone(&runner, walker), Zone::Battlefield);
    for prey in [walker, buried] {
        to_attack(&mut runner, P0);
        attack(
            &mut runner,
            vec![
                (savior, AttackTarget::Player(P1)),
                (mentor, AttackTarget::Player(P1)),
            ],
        );
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                aim(TargetRef::Object(prey))
            }
            _ => None,
        });
        assert_eq!(zone(&runner, prey), Zone::Exile);
        play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
    }
    assert_eq!(counters(&runner, savior, &CounterType::Plus1Plus1), 3);
    while runner.state().priority_player != P0 {
        runner.act(GameAction::PassPriority).expect("passes");
    }
    cast_at(&mut runner, removal, &[TargetRef::Object(savior)]);
    for (id, owner) in [(walker, P1), (buried, P2)] {
        assert_eq!(zone(&runner, id), Zone::Battlefield);
        assert_eq!(runner.state().objects[&id].controller, owner);
    }
}

// ---------------------------------------------------------------------------
// Sentinel Tower
// ---------------------------------------------------------------------------

const TOWER: &str = "Whenever an instant or sorcery spell is cast during your turn, this artifact deals damage to any target equal to 1 plus the number of instant and sorcery spells cast before that spell this turn.";

/// CR 603.3: conta as mágicas de todos, só até a que disparou; no turno dos outros, nada.
#[test]
fn sentinel_tower_grows_with_each_spell() {
    for turn in [P0, P1] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_artifact_from_oracle(turn, "Sentinel Tower", TOWER);
        let first = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Word", true, "You gain 1 life.")
            .id();
        let second = scenario
            .add_spell_to_hand_from_oracle(P1, "Quiet Reply", true, "You gain 1 life.")
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, first);
        let hit = |runner: &GameRunner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                aim(TargetRef::Player(P2))
            }
            _ => None,
        };
        play_until(
            &mut runner,
            |runner| {
                runner.state().priority_player == P1
                    && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            },
            hit,
        );
        cast(&mut runner, second);
        settle(&mut runner, hit);
        let lost = if turn == P0 { 1 + 2 } else { 0 };
        assert_eq!(runner.life(P2), 20 - lost);
    }
}

// ---------------------------------------------------------------------------
// Brothers Yamazaki
// ---------------------------------------------------------------------------

const BROTHERS: &str = "Bushido 1 (Whenever this creature blocks or becomes blocked, it gets +1/+1 until end of turn.)\nIf there are exactly two permanents named Brothers Yamazaki on the battlefield, the \"legend rule\" doesn't apply to them.\nEach other creature named Brothers Yamazaki gets +2/+2 and has haste.";

/// CR 704.5j: dois convivem (mesmo um de cada jogador na conta); o terceiro traz a regra de volta.
#[test]
fn brothers_yamazaki_live_together_in_pairs() {
    for (mine, theirs, left) in [(2, 0, 2), (3, 0, 1), (2, 1, 1), (1, 1, 1)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let mut add = |player: PlayerId, count: usize| {
            (0..count)
                .map(|_| {
                    scenario
                        .add_creature(player, "Brothers Yamazaki", 2, 1)
                        .as_legendary()
                        .from_oracle_text_with_keywords(&["bushido"], BROTHERS)
                        .id()
                })
                .collect::<Vec<_>>()
        };
        let mine = add(P0, mine);
        add(P1, theirs);
        let mut runner = scenario.build();
        runner.act(GameAction::PassPriority).expect("passes");
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
            |runner| match &runner.state().waiting_for {
                WaitingFor::ChooseLegend { .. } => Some(GameAction::ChooseLegend { keep: mine[0] }),
                _ => None,
            },
        );
        assert_eq!(names(&runner, P0, Zone::Battlefield).len(), left);
        let total = left + names(&runner, P1, Zone::Battlefield).len();
        let bonus = 2 * (total as i32 - 1);
        assert_eq!(stats(&runner, mine[0]), (Some(2 + bonus), Some(1 + bonus)));
    }
}

// ---------------------------------------------------------------------------
// Sulu
// ---------------------------------------------------------------------------

const HELMSMAN: &str =
    "Sulu stations Spacecraft and crews Vehicles as though his power were tripled.";

/// CR 702.122a: o poder 2 tripula como 6; o de outra criatura não muda.
#[test]
fn sulu_heroic_helmsman_crews_with_triple_power() {
    for (crew, sulu_crews, legal) in [(6, true, true), (7, true, false), (6, false, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let sulu = scenario
            .add_creature(P0, "Sulu, Heroic Helmsman", 2, 2)
            .from_oracle_text(HELMSMAN)
            .id();
        let other = scenario.add_creature(P0, "Quiet Elk", 2, 2).id();
        let ship = scenario
            .add_artifact_from_oracle(P0, "Quiet Skiff", "")
            .with_subtypes(vec!["Vehicle"])
            .from_oracle_text_with_keywords(&["crew"], &format!("Crew {crew}"))
            .id();
        let mut runner = scenario.build();
        let pilot = if sulu_crews { sulu } else { other };
        let crewed = [vec![], vec![pilot]].map(|creature_ids| {
            runner
                .act(GameAction::CrewVehicle {
                    vehicle_id: ship,
                    creature_ids,
                })
                .is_ok()
        });
        assert_eq!(crewed, [true, legal], "{crew} {sulu_crews}");
    }
}

const SWASHBUCKLER: &str = "First strike\nWhenever Sulu becomes tapped, if an Equipment or Spacecraft entered the battlefield under your control this turn, draw a card.";

/// Já funcionava: vira e compra só se um Equipamento seu entrou neste turno.
#[test]
fn sulu_space_swashbuckler_draws_when_tapped() {
    for (player, subtype, drawn) in [
        (P0, "Equipment", 1),
        (P0, "Spacecraft", 1),
        (P0, "Vehicle", 0),
        (P1, "Equipment", 0),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let sulu = scenario
            .add_creature(P0, "Sulu, Space Swashbuckler", 2, 2)
            .from_oracle_text_with_keywords(&["first strike"], SWASHBUCKLER)
            .id();
        let gear = scenario
            .add_artifact_to_hand_from_oracle(player, "Quiet Gear", "")
            .with_subtypes(vec![subtype])
            .flash()
            .id();
        let mut runner = scenario.build();
        while runner.state().priority_player != player {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        cast(&mut runner, gear);
        settle(&mut runner, |_| None);
        let before = names(&runner, P0, Zone::Hand).len();
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(sulu, AttackTarget::Player(P1))]);
        settle(&mut runner, |_| None);
        assert_eq!(names(&runner, P0, Zone::Hand).len(), before + drawn);
    }
}

// ---------------------------------------------------------------------------
// Booby Trap
// ---------------------------------------------------------------------------

const TRAP: &str = "As this artifact enters, choose an opponent and a card name other than a basic land card name.\nThe chosen player reveals each card they draw.\nWhen the chosen player draws a card with the chosen name, sacrifice this artifact. If you do, this artifact deals 10 damage to that player.";

/// CR 614.12a + CR 701.20a: escolhe jogador e nome; cada compra dele é revelada e a do nome
/// escolhido sacrifica a armadilha e custa 10.
#[test]
fn booby_trap_waits_for_the_named_card() {
    for (named, marked, hurt) in [
        ("Quiet Bait", P1, true),
        ("Quiet Bait", P2, false),
        ("Other Bait", P1, false),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_card_to_library_top(P1, "Quiet Bait");
        let trap = scenario
            .add_artifact_to_hand_from_oracle(P0, "Booby Trap", TRAP)
            .id();
        let mut runner = scenario.build();
        runner.state_mut().all_card_names = ["Quiet Bait", "Other Bait"]
            .map(String::from)
            .to_vec()
            .into();
        cast(&mut runner, trap);
        let mut asked = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { .. } => {
                asked += 1;
                if asked == 1 {
                    choose(&marked.0.to_string())
                } else {
                    choose(named)
                }
            }
            _ => None,
        });
        assert_eq!(asked, 2);
        let mut shown = Vec::new();
        while runner.state().active_player != P2 {
            let action = match &runner.state().waiting_for {
                WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                    attacks: vec![],
                    bands: vec![],
                },
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => panic!("unexpected prompt: {other:?}"),
            };
            for event in runner.act(action).expect("legal").events {
                if let GameEvent::CardsRevealed {
                    player, card_names, ..
                } = event
                {
                    shown.push((player, card_names));
                }
            }
        }
        let expected = if marked == P1 {
            vec![(P1, vec!["Quiet Bait".to_string()])]
        } else {
            vec![]
        };
        shown.retain(|(player, _)| *player == P1);
        assert_eq!(shown, expected);
        assert_eq!(runner.life(P1), if hurt { 10 } else { 20 });
        let end = if hurt {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, trap), end);
    }
}

// ---------------------------------------------------------------------------
// Circling Vultures
// ---------------------------------------------------------------------------

const VULTURES: &str = "Flying\nYou may discard this card any time you could cast an instant.\nAt the beginning of your upkeep, sacrifice this creature unless you exile the top creature card of your graveyard.";

/// CR 116.2e: descartar é ação especial: sem pilha, e a prioridade fica com quem descartou.
#[test]
fn circling_vultures_discard_themselves_without_the_stack() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let vultures = scenario
        .add_creature_to_hand_from_oracle(P1, "Circling Vultures", 3, 2, VULTURES)
        .id();
    scenario.add_enchantment_from_oracle(
        P0,
        "Quiet Hush",
        "Activated abilities can't be activated.",
    );
    let mut runner = scenario.build();
    while runner.state().priority_player != P1 {
        runner.act(GameAction::PassPriority).expect("passes");
    }
    assert!(activate(&mut runner, vultures, 0));
    assert!(runner.state().stack.is_empty());
    assert_eq!(zone(&runner, vultures), Zone::Graveyard);
    assert_eq!(runner.state().priority_player, P1);
}

// ---------------------------------------------------------------------------
// Aquamorph Entity
// ---------------------------------------------------------------------------

const AQUAMORPH: &str = "As this creature enters or is turned face up, it becomes your choice of 5/1 or 1/5.\nMorph {2}{U} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)";

/// CR 614.1e + CR 708.11: virada para cima, faz a mesma escolha.
#[test]
fn aquamorph_entity_chooses_as_it_is_turned_up() {
    for (pick, size) in [("5/1", (5, 1)), ("1/5", (1, 5))] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let entity = scenario
            .add_creature_to_hand_from_oracle(P0, "Aquamorph Entity", 0, 0, AQUAMORPH)
            .with_mana_cost(mana(2, vec![ManaCostShard::Blue, ManaCostShard::Blue]))
            .id();
        scenario.with_mana_pool(P0, pool(ManaType::Blue, 3));
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&entity].card_id;
        runner
            .act(GameAction::PlayFaceDown {
                object_id: entity,
                card_id,
            })
            .expect("casts face down");
        settle(&mut runner, |_| None);
        assert_eq!(stats(&runner, entity), (Some(2), Some(2)));
        give(&mut runner, P0, pool(ManaType::Blue, 3));
        runner
            .act(GameAction::TurnFaceUp {
                object_id: entity,
                x: 0,
            })
            .expect("turns up");
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { .. } => choose(pick),
            _ => None,
        });
        assert_eq!(zone(&runner, entity), Zone::Battlefield);
        assert_eq!(stats(&runner, entity), (Some(size.0), Some(size.1)));
    }
}

// ---------------------------------------------------------------------------
// Vision Charm
// ---------------------------------------------------------------------------

const VISION_CHARM: &str = "Choose one —\n• Target player mills four cards.\n• Choose a land type and a basic land type. Each land of the first chosen type becomes the second chosen type until end of turn.\n• Target artifact phases out. (While it's phased out, it's treated as though it doesn't exist. It phases in before its controller untaps during their next untap step.)";

/// CR 305.7: todo terreno do primeiro tipo, de qualquer jogador, vira só o segundo, até o fim do
/// turno.
#[test]
fn vision_charm_turns_one_land_type_into_another() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let forests = [P0, P1].map(|player| scenario.add_basic_land(player, ManaColor::Green));
    let plains = scenario.add_basic_land(P1, ManaColor::White);
    let charm = scenario
        .add_spell_to_hand_from_oracle(P0, "Vision Charm", true, VISION_CHARM)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, charm);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ModeChoice { .. } => Some(GameAction::SelectModes { indices: vec![1] }),
        WaitingFor::NamedChoice { choice_type, .. } => {
            if matches!(
                choice_type,
                engine::types::ability::ChoiceType::BasicLandType
            ) {
                choose("Island")
            } else {
                choose("Forest")
            }
        }
        _ => None,
    });
    let subtypes =
        |runner: &GameRunner, id: ObjectId| runner.state().objects[&id].card_types.subtypes.clone();
    for forest in forests {
        assert_eq!(subtypes(&runner, forest), ["Island"]);
    }
    assert_eq!(subtypes(&runner, plains), ["Plains"]);
    play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
    for forest in forests {
        assert_eq!(subtypes(&runner, forest), ["Forest"]);
    }
}

// ---------------------------------------------------------------------------
// Illusion of Choice
// ---------------------------------------------------------------------------

const ILLUSION: &str = "You choose how each player votes this turn.\nDraw a card.";
const COUNCIL: &str = "Will of the council — Starting with you, each player votes for carnage or homage. If carnage gets more votes, each opponent loses 3 life. If homage gets more votes or the vote is tied, you gain 3 life.";

/// CR 701.38: todos votam, na ordem, mas quem conjurou a Illusion decide cada voto, só neste turno.
#[test]
fn illusion_of_choice_votes_for_everyone() {
    use engine::types::game_state::VoteActor;
    for directed in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let illusion = scenario
            .add_spell_to_hand_from_oracle(P1, "Illusion of Choice", true, ILLUSION)
            .id();
        let council = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Council", false, COUNCIL)
            .id();
        let mut runner = scenario.build();
        if directed {
            while runner.state().priority_player != P1 {
                runner.act(GameAction::PassPriority).expect("passes");
            }
            cast(&mut runner, illusion);
            settle(&mut runner, |_| None);
            assert_eq!(names(&runner, P1, Zone::Hand).len(), 1);
            while runner.state().priority_player != P0 {
                runner.act(GameAction::PassPriority).expect("passes");
            }
        }
        cast(&mut runner, council);
        let mut voters = Vec::new();
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::VoteChoice { player, actor, .. } => {
                voters.push(*player);
                let expected = if directed {
                    VoteActor::Delegated(P1)
                } else {
                    VoteActor::SubjectActs
                };
                assert_eq!(*actor, expected);
                let decides = if directed { P1 } else { *player };
                assert_eq!(
                    authorized_submitter_for_player(runner.state(), decides),
                    decides
                );
                choose("carnage")
            }
            _ => None,
        });
        assert_eq!(voters, [P0, P1, P2]);
        assert_eq!([P0, P1, P2].map(|p| runner.life(p)), [20, 17, 17]);
        assert_eq!(runner.state().restrictions.len(), usize::from(directed));
        play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
        assert!(runner.state().restrictions.is_empty());
    }
}

// ---------------------------------------------------------------------------
// Artificial Evolution
// ---------------------------------------------------------------------------

const EVOLUTION: &str = "Change the text of target spell or permanent by replacing all instances of one creature type with another. The new creature type can't be Wall. (This effect lasts indefinitely.)";

/// CR 612.2: troca a palavra no texto e na linha de tipo; Wall e o próprio tipo não são opções.
#[test]
fn artificial_evolution_rewrites_a_lord() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let lord = scenario
        .add_creature(P1, "Quiet Elder", 2, 2)
        .with_subtypes(vec!["Elf"])
        .from_oracle_text("Other Elf creatures you control get +1/+1.")
        .id();
    let [elf, bear] = ["Elf", "Bear"].map(|kind| {
        scenario
            .add_creature(P1, &format!("Quiet {kind}"), 1, 1)
            .with_subtypes(vec![kind])
            .id()
    });
    let evolution = scenario
        .add_spell_to_hand_from_oracle(P0, "Artificial Evolution", true, EVOLUTION)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().all_creature_types =
        ["Bear", "Elf", "Ogre", "Wall"].map(String::from).to_vec();
    cast(&mut runner, evolution);
    assert_eq!(stats(&runner, elf), (Some(2), Some(2)));
    let mut asked = Vec::new();
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(lord)),
        WaitingFor::NamedChoice { options, .. } => {
            asked.push(options.clone());
            choose(if asked.len() == 1 { "Elf" } else { "Bear" })
        }
        _ => None,
    });
    assert_eq!(
        asked,
        [vec!["Bear", "Elf", "Ogre", "Wall"], vec!["Bear", "Ogre"]]
    );
    assert_eq!(runner.state().objects[&lord].card_types.subtypes, ["Bear"]);
    assert_eq!(stats(&runner, elf), (Some(1), Some(1)));
    assert_eq!(stats(&runner, bear), (Some(2), Some(2)));
}

// ---------------------------------------------------------------------------
// Defensive Formation e Loot, the Anomaly: o dano de combate
// ---------------------------------------------------------------------------

const FORMATION: &str = "Rather than the attacking player, you assign the combat damage of each creature attacking you. You can divide that creature's combat damage as you choose among any of the creatures blocking it.";

fn block(runner: &mut GameRunner, pairs: &[(ObjectId, ObjectId)]) {
    play_until(
        runner,
        |runner| {
            matches!(
                runner.state().waiting_for,
                WaitingFor::DeclareBlockers { .. }
            )
        },
        |_| None,
    );
    runner
        .act(GameAction::DeclareBlockers {
            assignments: pairs.to_vec(),
        })
        .expect("blocks");
}

/// CR 510.1c: quem é atacado divide o dano do atacante; atacando outro jogador, divide o atacante.
#[test]
fn defensive_formation_divides_the_attackers_damage() {
    for (formation_of, divides) in [(Some(P1), P1), (Some(P2), P0), (None, P0)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        if let Some(player) = formation_of {
            scenario.add_enchantment_from_oracle(player, "Defensive Formation", FORMATION);
        }
        let raider = scenario.add_creature(P0, "Quiet Giant", 4, 9).id();
        let guards =
            ["Quiet Elk", "Quiet Ox"].map(|name| scenario.add_creature(P1, name, 1, 4).id());
        let mut runner = scenario.build();
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(raider, AttackTarget::Player(P1))]);
        block(&mut runner, &guards.map(|guard| (guard, raider)));
        let mut asked = None;
        let after = at(P0, Phase::EndCombat);
        play_until(&mut runner, after, |runner| {
            match &runner.state().waiting_for {
                WaitingFor::AssignCombatDamage { player, .. } => {
                    asked = Some(*player);
                    Some(GameAction::AssignCombatDamage {
                        mode: Default::default(),
                        assignments: vec![(guards[0], 2), (guards[1], 2)],
                        trample_damage: 0,
                        controller_damage: 0,
                    })
                }
                _ => None,
            }
        });
        assert_eq!(asked, Some(divides));
        for guard in guards {
            assert_eq!(runner.state().objects[&guard].damage_marked, 2);
        }
    }
}

const ANOMALY: &str = "If Loot's power is negative, he assigns combat damage as though his power were positive.\nThreshold — Sacrifice another creature or planeswalker: Loot gets -2/-0 until end of turn. Activate only if there are seven or more cards in your graveyard.";

const ZIMONE: &str = "Zimone assigns combat damage as though her power were positive.\nWhenever one or more cards are put into your graveyard from your library, Zimone becomes prepared.";

/// CR 510.1a + CR 107.1b: -2 de poder causa 2; -4 causa 4. Sem o texto, poder negativo causa 0.
#[test]
fn loot_the_anomaly_hits_with_negative_power() {
    for (name, text, activations, dealt) in [
        ("Loot, the Anomaly", ANOMALY, 0, 2),
        ("Loot, the Anomaly", ANOMALY, 1, 4),
        ("Loot, the Anomaly", "", 0, 0),
        ("Zimone the Calculating", ZIMONE, 0, 2),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.with_graveyard(P0, &["A", "B", "C", "D", "E", "F", "G"]);
        let loot = scenario
            .add_creature(P0, name, -2, 4)
            .from_oracle_text(text)
            .id();
        let fodder = scenario.add_creature(P0, "Quiet Elk", 1, 1).id();
        let mut runner = scenario.build();
        for _ in 0..activations {
            runner.activate(loot, 0).pay_with(&[fodder]).resolve();
        }
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(loot, AttackTarget::Player(P1))]);
        settle(&mut runner, |_| None);
        play_until(&mut runner, at(P0, Phase::EndCombat), |_| None);
        assert_eq!(runner.life(P1), 20 - dealt);
    }
}

// ---------------------------------------------------------------------------
// Flitwing, Lyev Detective
// ---------------------------------------------------------------------------

const FLITWING: &str = "Flying\nIf you would create one or more tokens, you may create that many Clue tokens instead. (They're artifacts with \"{2}, Sacrifice this token: Draw a card.\")";

/// CR 614.1a: tantas pistas quantas fichas seriam, se você quiser; fichas dos outros, não.
#[test]
fn flitwing_turns_tokens_into_clues() {
    for (maker, accepts) in [(P0, true), (P0, false), (P1, true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario
            .add_creature(P0, "Flitwing, Lyev Detective", 1, 1)
            .from_oracle_text_with_keywords(&["flying"], FLITWING);
        let spell = scenario
            .add_spell_to_hand_from_oracle(
                maker,
                "Quiet Muster",
                true,
                "Create three 1/1 white Soldier creature tokens.",
            )
            .id();
        let mut runner = scenario.build();
        while runner.state().priority_player != maker {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        cast(&mut runner, spell);
        let mut asked = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ReplacementChoice { .. } => {
                asked += 1;
                Some(GameAction::ChooseReplacement {
                    index: usize::from(!accepts),
                })
            }
            _ => None,
        });
        assert_eq!(asked, usize::from(maker == P0));
        let made: Vec<_> = runner
            .state()
            .objects
            .values()
            .filter(|object| object.is_token && object.zone == Zone::Battlefield)
            .map(|object| (object.name.clone(), object.controller))
            .collect();
        let name = if maker == P0 && accepts {
            "Clue"
        } else {
            "Soldier"
        };
        assert_eq!(made, vec![(name.to_string(), maker); 3]);
    }
}

// ---------------------------------------------------------------------------
// Chira, All In
// ---------------------------------------------------------------------------

const CHIRA: &str = "Whenever you discard one or more cards at random, select one or more targets at random, choose one or more modes at random, flip one or more coins, or roll one or more dice, put a +1/+1 counter on Chira and create a tapped Treasure token.";

/// Cada ato ao acaso dispara uma vez: descarte, moeda, dados, alvo e modo; o escolhido não, e o dos
/// outros também não.
#[test]
fn chira_bets_on_every_random_act() {
    for (caster, text, fires) in [
        (P0, "Discard two cards at random.", 1),
        (P0, "Discard two cards.", 0),
        (P0, "Flip two coins.", 1),
        (P0, "Roll two d6.", 1),
        (
            P0,
            "Quiet Gamble deals 2 damage to any target chosen at random.",
            1,
        ),
        (
            P0,
            "Choose one at random —\n• You gain 1 life.\n• You gain 2 life.",
            1,
        ),
        (P1, "Flip two coins.", 0),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let chira = scenario
            .add_creature(P0, "Chira, All In", 3, 3)
            .from_oracle_text(CHIRA)
            .id();
        for player in [P0, P1] {
            scenario.with_cards_in_hand(player, &["A", "B", "C"]);
            scenario.add_creature_to_graveyard(player, "Quiet Shade", 1, 1);
        }
        let spell = scenario
            .add_spell_to_hand_from_oracle(caster, "Quiet Gamble", true, text)
            .id();
        let mut runner = scenario.build();
        while runner.state().priority_player != caster {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        cast(&mut runner, spell);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::DiscardChoice { cards, count, .. } => Some(GameAction::SelectCards {
                cards: cards.iter().take(*count).copied().collect(),
            }),
            _ => None,
        });
        let treasures: Vec<bool> = runner
            .state()
            .objects
            .values()
            .filter(|object| object.name == "Treasure" && object.controller == P0)
            .map(|object| object.tapped)
            .collect();
        assert_eq!(treasures, vec![true; fires], "{text}");
        if zone(&runner, chira) == Zone::Battlefield {
            assert_eq!(
                counters(&runner, chira, &CounterType::Plus1Plus1),
                fires as u32,
                "{text}"
            );
        }
    }
}

/// CR 115.1: quem ativa não escolhe o alvo sorteado; entre vários legais, o jogo escolhe um só.
#[test]
fn goblin_test_pilot_has_its_target_drawn_by_the_game() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let pilot = scenario
        .add_creature(P0, "Goblin Test Pilot", 0, 4)
        .from_oracle_text(
            "Flying\n{T}: This creature deals 2 damage to any target chosen at random.",
        )
        .id();
    let mut runner = scenario.build();
    assert!(activate(&mut runner, pilot, 0));
    settle(&mut runner, |_| None);
    let lost: i32 = [P0, P1, P2]
        .iter()
        .map(|player| 20 - runner.life(*player))
        .sum();
    let marked = runner.state().objects[&pilot].damage_marked as i32;
    assert_eq!(lost + marked, 2);
}

// ---------------------------------------------------------------------------
// Glava, Five-Advents Mage
// ---------------------------------------------------------------------------

const GLAVA: &str = "Whenever you cast a permanent spell with {X} in its mana cost or activate an ability with {X} in its activation cost that isn't a mana ability, you may have the value of X become 5. Do this only once each turn.";

/// CR 107.3: o X da mágica ou da habilidade vira 5; uma vez por turno, valendo para as duas metades.
#[test]
fn glava_makes_x_five_once_each_turn() {
    for first in ["spell", "ability"] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario
            .add_creature(P0, "Glava, Five-Advents Mage", 5, 5)
            .from_oracle_text(GLAVA);
        let hydra = scenario
            .add_creature_to_hand_from_oracle(
                P0,
                "Quiet Hydra",
                0,
                0,
                "This creature enters with X +1/+1 counters on it.",
            )
            .with_mana_cost(mana(0, vec![ManaCostShard::X]))
            .id();
        let font = scenario
            .add_artifact_from_oracle(P0, "Quiet Font", "{X}: You gain X life.")
            .id();
        scenario.with_mana_pool(P0, colorless(4));
        let mut runner = scenario.build();
        let order = if first == "spell" {
            ["spell", "ability"]
        } else {
            ["ability", "spell"]
        };
        let mut offered = 0;
        for what in order {
            if what == "spell" {
                runner.cast(hydra).x(2).commit();
            } else {
                runner
                    .act(GameAction::ActivateAbility {
                        source_id: font,
                        ability_index: 0,
                        payment_mode: CastPaymentMode::Auto,
                    })
                    .expect("activates");
            }
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 2 }),
                WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
                WaitingFor::OptionalEffectChoice { .. } => {
                    offered += 1;
                    accept()
                }
                _ => None,
            });
        }
        assert_eq!(offered, 1);
        let (size, life) = if first == "spell" { (5, 22) } else { (2, 25) };
        assert_eq!(stats(&runner, hydra), (Some(size), Some(size)));
        assert_eq!(runner.life(P0), life);
    }
}

// ---------------------------------------------------------------------------
// Eriette
// ---------------------------------------------------------------------------

const BEGUILER: &str = "Lifelink\nWhenever an Aura you control becomes attached to a nonland permanent an opponent controls with mana value less than or equal to that Aura's mana value, gain control of that permanent for as long as that Aura is attached to it.";

/// CR 611.2b: só quando o valor de mana da permanente não passa o da Aura, e só enquanto a Aura
/// estiver nela.
#[test]
fn eriette_the_beguiler_keeps_what_the_aura_holds() {
    for (cost, caster, taken) in [(2, P0, true), (3, P0, false), (2, P1, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario
            .add_creature(P0, "Eriette, the Beguiler", 4, 4)
            .from_oracle_text_with_keywords(&["lifelink"], BEGUILER);
        let prize = scenario
            .add_creature(P2, "Quiet Elk", 2, 2)
            .with_mana_cost(mana(cost, vec![]))
            .id();
        let aura = scenario
            .add_enchantment_to_hand_from_oracle(caster, "Quiet Ribbon", "")
            .with_subtypes(vec!["Aura"])
            .from_oracle_text_with_keywords(&["enchant"], "Enchant creature")
            .with_mana_cost(mana(2, vec![]))
            .flash()
            .id();
        let removal = scenario
            .add_spell_to_hand_from_oracle(P1, "Quiet End", true, "Destroy target enchantment.")
            .id();
        scenario.with_mana_pool(caster, colorless(2));
        let mut runner = scenario.build();
        while runner.state().priority_player != caster {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        cast_at(&mut runner, aura, &[TargetRef::Object(prize)]);
        assert_eq!(zone(&runner, aura), Zone::Battlefield);
        let controller = |runner: &GameRunner| runner.state().objects[&prize].controller;
        assert_eq!(
            controller(&runner),
            if taken { P0 } else { P2 },
            "{cost} {caster:?}"
        );
        while runner.state().priority_player != P1 {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        cast_at(&mut runner, removal, &[TargetRef::Object(aura)]);
        assert_eq!(zone(&runner, aura), Zone::Graveyard);
        assert_eq!(controller(&runner), P2);
    }
}

// ---------------------------------------------------------------------------
// Unpredictable Cyclone
// ---------------------------------------------------------------------------

const CYCLONE: &str = "If a cycling ability of another nonland card would cause you to draw a card, instead exile cards from the top of your library until you exile a card that shares a card type with the cycled card. You may cast that card without paying its mana cost. Then put the exiled cards that weren't cast this way on the bottom of your library in a random order.\nCycling {2} ({2}, Discard this card: Draw a card.)";

/// CR 614.1a + CR 702.29a: a compra de reciclar vira a procura de um card do mesmo tipo, conjurado
/// de graça se você quiser; terreno reciclado e compra comum seguem iguais.
#[test]
fn unpredictable_cyclone_trades_the_cycled_draw() {
    for (cycled, casts) in [("creature", true), ("creature", false), ("land", true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_enchantment_from_oracle(P0, "Unpredictable Cyclone", CYCLONE);
        let prize = scenario
            .add_creature_to_library_top(P0, "Quiet Giant", 6, 6)
            .with_mana_cost(mana(6, vec![]))
            .id();
        let skipped = scenario
            .add_spell_to_library_top(P0, "Quiet Word", true)
            .id();
        let text = "Cycling {1}";
        let card = if cycled == "land" {
            scenario
                .add_land_to_hand(P0, "Quiet Mire")
                .from_oracle_text_with_keywords(&["cycling"], text)
                .id()
        } else {
            scenario
                .add_creature_to_hand_from_oracle(P0, "Quiet Drake", 2, 2, text)
                .id()
        };
        scenario.with_mana_pool(P0, colorless(1));
        let mut runner = scenario.build();
        assert!(activate(&mut runner, card, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: casts })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, card), Zone::Graveyard);
        if cycled == "land" {
            assert_eq!(zone(&runner, skipped), Zone::Hand);
            assert_eq!(zone(&runner, prize), Zone::Library);
            continue;
        }
        assert!(names(&runner, P0, Zone::Hand).is_empty());
        let end = if casts {
            Zone::Battlefield
        } else {
            Zone::Library
        };
        assert_eq!(zone(&runner, prize), end);
        assert_eq!(zone(&runner, skipped), Zone::Library);
        let library = runner.state().library_of(P0);
        let moved = if casts { 1 } else { 2 };
        assert!(library
            .iter()
            .skip(library.len() - moved)
            .any(|id| *id == skipped));
    }
}

// ---------------------------------------------------------------------------
// Heart of Kiran
// ---------------------------------------------------------------------------

const HEART: &str = "Flying, vigilance\nCrew 3 (Tap any number of creatures you control with total power 3 or more: This Vehicle becomes an artifact creature until end of turn.)\nYou may remove a loyalty counter from a planeswalker you control rather than pay Heart of Kiran's crew cost.";

/// CR 118.9: um marcador de lealdade de um planeswalker seu no lugar de virar criaturas, só para a
/// própria Heart of Kiran.
#[test]
fn heart_of_kiran_crews_with_loyalty() {
    for (walker_of, loyalty, legal) in [(P0, 3, true), (P0, 1, true), (P1, 3, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let mut vehicle = |name: &str, text: &str| {
            scenario
                .add_artifact_from_oracle(P0, name, "")
                .with_subtypes(vec!["Vehicle"])
                .from_oracle_text_with_keywords(&["flying", "vigilance", "crew"], text)
                .id()
        };
        let heart = vehicle("Heart of Kiran", HEART);
        let other = vehicle("Quiet Skiff", "Crew 3");
        let walker = scenario
            .add_planeswalker_from_oracle(walker_of, "Quiet Sage", "Sage", loyalty, "")
            .id();
        let mut runner = scenario.build();
        let crew = |runner: &mut GameRunner, vehicle_id: ObjectId, with: Vec<ObjectId>| {
            runner
                .act(GameAction::CrewVehicle {
                    vehicle_id,
                    creature_ids: with,
                })
                .is_ok()
        };
        assert!(!crew(&mut runner, other, vec![]));
        assert_eq!(crew(&mut runner, heart, vec![]), legal);
        if !legal {
            continue;
        }
        let WaitingFor::CrewVehicle {
            eligible_creatures, ..
        } = &runner.state().waiting_for
        else {
            panic!("expected the crew choice")
        };
        assert_eq!(*eligible_creatures, [walker]);
        assert!(crew(&mut runner, heart, vec![walker]));
        settle(&mut runner, |_| None);
        let end = if loyalty == 1 {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, walker), end);
        if loyalty > 1 {
            assert_eq!(
                counters(&runner, walker, &CounterType::Loyalty),
                loyalty - 1
            );
        }
        let types = &runner.state().objects[&heart].card_types.core_types;
        assert!(types.contains(&CoreType::Creature));
    }
}

// ---------------------------------------------------------------------------
// Já funcionavam: Standard Bearer, Eriette of the Charmed Apple, Loot
// ---------------------------------------------------------------------------

const BEARER: &str = "While an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able.";

/// CR 601.2c: o oponente só pode apontar a mágica para o Flagbearer; quem o controla, não.
#[test]
fn standard_bearer_draws_every_opposing_spell() {
    for (caster, legal) in [(P0, false), (P2, false), (P1, true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario
            .add_creature(P1, "Standard Bearer", 1, 1)
            .with_subtypes(vec!["Human", "Flagbearer"])
            .from_oracle_text(BEARER);
        let elk = scenario.add_creature(P1, "Quiet Elk", 2, 2).id();
        let spell = scenario
            .add_spell_to_hand_from_oracle(caster, "Quiet End", true, "Destroy target creature.")
            .id();
        let mut runner = scenario.build();
        while runner.state().priority_player != caster {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        cast(&mut runner, spell);
        let picked = matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ) && runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(elk)),
            })
            .is_ok();
        assert_eq!(picked, legal, "{caster:?}");
    }
}

const CHARMED_APPLE: &str = "Each creature that's enchanted by an Aura you control can't attack you or planeswalkers you control.\nAt the beginning of your end step, each opponent loses X life and you gain X life, where X is the number of Auras you control.";

/// CR 508.1c: a criatura encantada por Aura sua não ataca você, mas ataca os outros; no seu passo
/// final, 1 de vida de cada oponente por Aura, e 1 ganho por Aura para você.
#[test]
fn eriette_of_the_charmed_apple_guards_and_drains() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario
        .add_creature(P0, "Eriette of the Charmed Apple", 2, 4)
        .from_oracle_text(CHARMED_APPLE);
    let [charmed, free] =
        ["Quiet Elk", "Quiet Ox"].map(|name| scenario.add_creature(P1, name, 2, 2).id());
    let aura = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Quiet Ribbon", "")
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["enchant"], "Enchant creature")
        .id();
    let mut runner = scenario.build();
    cast_at(&mut runner, aura, &[TargetRef::Object(charmed)]);
    to_attack(&mut runner, P1);
    let lives = [P0, P1, P2].map(|player| runner.life(player));
    assert_eq!(lives, [21, 19, 19]);
    for (attacker, target, legal) in [(charmed, P0, false), (charmed, P2, true), (free, P0, true)] {
        let mut probe = GameRunner::from_state(runner.state().clone());
        let result = probe.act(GameAction::DeclareAttackers {
            attacks: vec![(attacker, AttackTarget::Player(target))],
            bands: vec![],
        });
        assert_eq!(result.is_ok(), legal, "{attacker:?} {target:?}");
    }
}

const KEY: &str = "Ward {1}\nAt the beginning of your upkeep, exile the top X cards of your library, where X is the number of card types among other nonland permanents you control. You may play those cards this turn.";

/// CR 205.2a: tipos distintos entre as outras permanentes suas que não são terreno.
#[test]
fn loot_the_key_to_everything_opens_one_card_per_type() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::End);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario
        .add_creature(P0, "Loot, the Key to Everything", 1, 2)
        .from_oracle_text_with_keywords(&["ward"], KEY);
    scenario.add_artifact_from_oracle(P0, "Quiet Trinket", "");
    scenario.add_artifact_from_oracle(P0, "Quiet Gear", "");
    scenario.add_enchantment_from_oracle(P0, "Quiet Aura", "");
    scenario.add_basic_land(P0, ManaColor::Green);
    scenario.add_creature(P1, "Quiet Elk", 1, 1);
    let mut runner = scenario.build();
    play_until(
        &mut runner,
        |runner| {
            quiet(runner)
                && runner.state().turn_number > 2
                && runner.state().active_player == P0
                && runner.state().phase == Phase::Upkeep
        },
        |_| None,
    );
    assert_eq!(names(&runner, P0, Zone::Exile).len(), 2);
}

// ---------------------------------------------------------------------------
// The Unagi of Kyoshi Island
// ---------------------------------------------------------------------------

/// CR 702.21a + CR 701.67a: quem mira a Unagi paga {4} virando artefatos e criaturas, mana ou os
/// dois; sem pagar tudo, a mágica é anulada.
#[test]
fn the_unagi_lets_its_ward_be_paid_by_tapping() {
    for (helpers, mana_left, resolves) in [(4, 0, true), (2, 2, true), (3, 0, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let unagi = scenario
            .add_creature(P1, "The Unagi of Kyoshi Island", 5, 5)
            .from_oracle_text_with_keywords(
                &["flash", "ward"],
                "Flash\nWard—Waterbend {4}. (Whenever this creature becomes the target of a spell or ability an opponent controls, counter it unless that player pays {4}. They can tap their artifacts and creatures to help. Each one pays for {1}.)",
            )
            .id();
        for index in 0..helpers {
            scenario.add_creature(P0, &format!("Quiet Helper {index}"), 1, 1);
        }
        scenario.add_enchantment_from_oracle(
            P0,
            "Quiet Tide",
            "Whenever you waterbend, earthbend, firebend, or airbend, draw a card.",
        );
        let bolt = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Quiet Curse",
                true,
                "Destroy target creature an opponent controls.",
            )
            .id();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(mana_left));
        cast(&mut runner, bolt);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::UnlessPaymentChooseCost { player, costs, .. } => {
                assert_eq!(*player, P0);
                Some(GameAction::ChooseUnlessCostBranch {
                    choice: if resolves {
                        UnlessCostBranch::Pay {
                            index: costs.len().min(helpers + 1) - 1,
                        }
                    } else {
                        UnlessCostBranch::Decline
                    },
                })
            }
            WaitingFor::UnlessPayment { .. } => Some(GameAction::PayUnlessCost { pay: true }),
            WaitingFor::PayCost { choices, count, .. } => Some(GameAction::SelectCards {
                cards: choices[..*count].to_vec(),
            }),
            _ => None,
        });
        let end = if resolves {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, unagi), end, "{helpers} + {mana_left}");
        // CR 701.67c: pagar o custo, como for, é fazer waterbend.
        let drawn = names(&runner, P0, Zone::Hand).len();
        assert_eq!(drawn, usize::from(resolves));
    }
}
