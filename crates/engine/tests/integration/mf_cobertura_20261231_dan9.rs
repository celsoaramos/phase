//! Cobertura de cartas, 31/12/2026: leilões de vida, cópias de tudo o que foi exilado e
//! registros do turno.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{ChosenAttribute, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::{parse_counter_type, CounterType};
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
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

// ---------------------------------------------------------------------------
// War Historian
// ---------------------------------------------------------------------------

const HISTORIAN: &str =
    "Reach\nThis creature has indestructible as long as it attacked a battle this turn.";

/// CR 508.1b: só atacar uma batalha dá a indestrutibilidade, e só naquele turno.
#[test]
fn war_historian_is_indestructible_after_attacking_a_battle() {
    for battle in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let historian = scenario
            .add_creature_from_oracle(P0, "War Historian", 3, 3, HISTORIAN)
            .id();
        let siege = scenario.add_creature(P0, "Quiet Siege", 0, 0).id();
        let mut runner = scenario.build();
        let object = runner.state_mut().objects.get_mut(&siege).expect("siege");
        object.card_types.core_types = vec![CoreType::Battle];
        object.card_types.subtypes = vec!["Siege".to_string()];
        object.base_card_types = object.card_types.clone();
        object.power = None;
        object.toughness = None;
        object.base_power = None;
        object.base_toughness = None;
        object.defense = Some(9);
        object.base_defense = Some(9);
        object.counters.insert(CounterType::Defense, 9);
        object.chosen_attributes.push(ChosenAttribute::Player(P1));
        to_attack(&mut runner, P0);
        let target = if battle {
            AttackTarget::Battle(siege)
        } else {
            AttackTarget::Player(P1)
        };
        attack(&mut runner, vec![(historian, target)]);
        let sturdy = |runner: &GameRunner| {
            runner.state().objects[&historian].has_keyword(&Keyword::Indestructible)
        };
        assert_eq!(sturdy(&runner), battle);
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        assert!(!sturdy(&runner), "only that turn");
    }
}

// ---------------------------------------------------------------------------
// Churning Reservoir
// ---------------------------------------------------------------------------

const RESERVOIR: &str = "At the beginning of your upkeep, put an oil counter on another target nontoken artifact or creature you control.\n{2}, {T}: Create a 1/1 red Phyrexian Goblin creature token. Activate only if an oil counter was removed from a permanent you controlled this turn or a permanent with an oil counter on it was put into a graveyard this turn.";

/// CR 122.1 + CR 122.2: vale um marcador de óleo removido de uma permanente sua ou o cemitério
/// receber uma permanente com óleo; nada disso, não ativa.
#[test]
fn churning_reservoir_needs_an_oil_counter_to_have_gone() {
    enum Loss {
        None,
        OtherKind,
        Removed,
        Died,
    }
    for (loss, active) in [
        (Loss::None, false),
        (Loss::OtherKind, false),
        (Loss::Removed, true),
        (Loss::Died, true),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let reservoir = scenario
            .add_artifact_from_oracle(P0, "Churning Reservoir", RESERVOIR)
            .id();
        let kind = if matches!(loss, Loss::OtherKind) {
            "charge"
        } else {
            "oil"
        };
        let drain = scenario
            .add_artifact_from_oracle(
                P0,
                "Quiet Drain",
                &format!("Remove a {kind} counter from this artifact: You gain 1 life."),
            )
            .id();
        let bear = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
        let bolt = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Bolt", true, "Destroy target creature.")
            .id();
        scenario.with_mana_pool(P0, colorless(2));
        let mut runner = scenario.build();
        for id in [drain, bear] {
            runner
                .state_mut()
                .objects
                .get_mut(&id)
                .expect("permanent")
                .counters
                .insert(parse_counter_type(kind), 1);
        }
        match loss {
            Loss::None => {}
            Loss::OtherKind | Loss::Removed => {
                assert!(activate(&mut runner, drain, 0));
                settle(&mut runner, |_| None);
            }
            Loss::Died => {
                cast(&mut runner, bolt);
                settle(&mut runner, |runner| match &runner.state().waiting_for {
                    WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(bear)),
                    _ => None,
                });
                assert_eq!(zone(&runner, bear), Zone::Graveyard);
            }
        }
        assert_eq!(activate(&mut runner, reservoir, 0), active);
        if active {
            settle(&mut runner, |_| None);
            let goblins = runner
                .state()
                .battlefield
                .iter()
                .filter(|id| {
                    let object = &runner.state().objects[id];
                    object.is_token && object.controller == P0
                })
                .count();
            assert_eq!(goblins, 1);
        }
    }
}

// ---------------------------------------------------------------------------
// Skophos Maze-Warden
// ---------------------------------------------------------------------------

const WARDEN: &str = "{1}: This creature gets +1/-1 until end of turn.\nWhenever another creature becomes the target of an ability of a land you control named Labyrinth of Skophos, you may have this creature fight that creature. (Each deals damage equal to its power to the other.)";

/// CR 113.7: só a habilidade de um Labyrinth of Skophos seu dispara a luta.
#[test]
fn skophos_maze_warden_fights_what_the_labyrinth_targets() {
    for (name, mine, fights) in [
        ("Labyrinth of Skophos", true, true),
        ("Quiet Labyrinth", true, false),
        ("Labyrinth of Skophos", false, false),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let warden = scenario
            .add_creature_from_oracle(P0, "Skophos Maze-Warden", 3, 4, WARDEN)
            .id();
        let elk = scenario.add_creature(P1, "Quiet Elk", 2, 3).id();
        let owner = if mine { P0 } else { P1 };
        let maze = scenario
            .add_land_from_oracle(owner, name, "{T}: Tap target creature.")
            .id();
        let mut runner = scenario.build();
        if !mine {
            play_until(
                &mut runner,
                |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1),
                |_| None,
            );
        }
        assert!(activate(&mut runner, maze, 0));
        let mut asked = false;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(elk)),
            WaitingFor::OptionalEffectChoice { .. } => {
                asked = true;
                accept()
            }
            _ => None,
        });
        assert_eq!(asked, fights, "{name}, mine {mine}");
        assert_eq!(zone(&runner, elk) == Zone::Graveyard, fights);
        assert_eq!(
            runner.state().objects[&warden].damage_marked,
            if fights { 2 } else { 0 }
        );
    }
}

// ---------------------------------------------------------------------------
// Foul Emissary
// ---------------------------------------------------------------------------

const EMISSARY: &str = "When this creature enters, look at the top four cards of your library. You may reveal a creature card from among them and put it into your hand. Put the rest on the bottom of your library in any order.\nWhen you sacrifice this creature while casting a spell with emerge, create a 3/2 colorless Eldrazi Horror creature token.";
const EMERGED: &str = "Emerge {6}{U} (You may cast this spell by sacrificing a creature and paying the emerge cost reduced by that creature's mana value.)";

fn horrors(runner: &GameRunner) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let object = &runner.state().objects[id];
            object.is_token && object.power == Some(3) && object.toughness == Some(2)
        })
        .count()
}

/// CR 702.119a: sacrificada para o custo de emergir, deixa a ficha; por outro motivo, não.
#[test]
fn foul_emissary_leaves_a_horror_behind_an_emerge_spell() {
    for emerge in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let emissary = scenario
            .add_creature_from_oracle(P0, "Foul Emissary", 1, 1, EMISSARY)
            .with_mana_cost(mana(2, vec![ManaCostShard::Green]))
            .id();
        let altar = scenario
            .add_artifact_from_oracle(P0, "Quiet Altar", "Sacrifice a creature: You gain 1 life.")
            .id();
        let titan = scenario
            .add_creature_to_hand_from_oracle(P0, "Quiet Titan", 5, 5, EMERGED)
            .with_mana_cost(mana(9, vec![ManaCostShard::Blue]))
            .id();
        let mut pool_of = pool(ManaType::Blue, 1);
        pool_of.extend(colorless(3));
        scenario.with_mana_pool(P0, pool_of);
        let mut runner = scenario.build();
        if emerge {
            cast(&mut runner, titan);
        } else {
            assert!(activate(&mut runner, altar, 0));
        }
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::PayCost { choices, .. } => {
                assert!(choices.contains(&emissary));
                Some(GameAction::SelectCards {
                    cards: vec![emissary],
                })
            }
            WaitingFor::CastingVariantChoice { .. } => {
                Some(GameAction::ChooseCastingVariant { index: 1 })
            }
            WaitingFor::AlternativeCastChoice { .. } => Some(GameAction::ChooseAlternativeCast {
                choice: engine::types::actions::AlternativeCastDecision::Alternative,
            }),
            WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
            _ => None,
        });
        assert_eq!(zone(&runner, emissary), Zone::Graveyard);
        assert_eq!(horrors(&runner), usize::from(emerge));
    }
}

// ---------------------------------------------------------------------------
// Silver Surfer, Cosmic Voyager
// ---------------------------------------------------------------------------

const SURFER: &str = "Flash\nFlying\nWhen Silver Surfer enters, exile any number of other target permanents you control. Return those cards to the battlefield under their owner's control at the beginning of the next end step. If a land enters this way, it enters tapped.";

/// CR 614.12: só o terreno volta virado.
#[test]
fn silver_surfer_returns_lands_tapped() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let forest = scenario.add_basic_land(P0, ManaColor::Green);
    let surfer = scenario
        .add_creature_to_hand_from_oracle(P0, "Silver Surfer, Cosmic Voyager", 5, 5, SURFER)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, surfer);
    let mut targets = vec![forest, bear];
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TriggerTargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: targets.pop().map(TargetRef::Object),
        }),
        _ => None,
    });
    assert_eq!(
        (zone(&runner, bear), zone(&runner, forest)),
        (Zone::Exile, Zone::Exile)
    );
    play_until(&mut runner, at(P0, Phase::End), |_| None);
    assert_eq!(
        (zone(&runner, bear), zone(&runner, forest)),
        (Zone::Battlefield, Zone::Battlefield)
    );
    assert!(!runner.state().objects[&bear].tapped);
    assert!(runner.state().objects[&forest].tapped);
}

// ---------------------------------------------------------------------------
// Keen-Eared Sentry
// ---------------------------------------------------------------------------

const SENTRY: &str = "You have hexproof. (You can't be the target of spells or abilities your opponents control.)\nEach opponent can't venture into the dungeon more than once each turn.";
const DELVE: &str = "Venture into the dungeon.";

/// CR 101.2: o segundo mergulho do oponente no turno não faz nada; o seu faz.
#[test]
fn keen_eared_sentry_allows_opponents_one_venture_a_turn() {
    for (sentry_owner, rooms) in [(P1, 1), (P0, 2)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_creature_from_oracle(sentry_owner, "Keen-Eared Sentry", 2, 1, SENTRY);
        let spells = ["A", "B"].map(|name| {
            scenario
                .add_spell_to_hand_from_oracle(P0, &format!("Quiet Delve {name}"), true, DELVE)
                .id()
        });
        let mut runner = scenario.build();
        let mut events = 0;
        for spell in spells {
            cast(&mut runner, spell);
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::ChooseDungeon { options, .. } => {
                    events += 1;
                    Some(GameAction::ChooseDungeon {
                        dungeon: options[0].dungeon,
                    })
                }
                WaitingFor::ChooseDungeonRoom { .. } => {
                    events += 1;
                    Some(GameAction::ChooseDungeonRoom { room_index: 1 })
                }
                WaitingFor::ScryChoice { cards, .. } => Some(GameAction::SelectCards {
                    cards: cards.clone(),
                }),
                _ => None,
            });
        }
        assert_eq!(events, rooms);
    }
}

// ---------------------------------------------------------------------------
// Evolving Door
// ---------------------------------------------------------------------------

const DOOR: &str = "{1}, {T}, Sacrifice a creature: Count the colors of the sacrificed creature, then search your library for a creature card that's exactly that many colors plus one. Exile that card, then shuffle. You may cast the exiled card. Activate only as a sorcery.";

/// CR 105.2: só vale a criatura com exatamente uma cor a mais que a sacrificada.
#[test]
fn evolving_door_finds_one_more_color() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let door = scenario
        .add_artifact_from_oracle(P0, "Evolving Door", DOOR)
        .id();
    let bear = scenario
        .add_creature(P0, "Quiet Bear", 2, 2)
        .with_color(vec![ManaColor::Green])
        .id();
    let colors = [ManaColor::Green, ManaColor::Red, ManaColor::White];
    let shelf: Vec<ObjectId> = (0..=3)
        .map(|count| {
            scenario
                .add_spell_to_library_top(P0, &format!("Quiet Hybrid {count}"), false)
                .as_creature()
                .with_mana_cost(mana(0, vec![]))
                .with_color(colors[..count].to_vec())
                .id()
        })
        .collect();
    scenario.with_mana_pool(P0, colorless(1));
    let mut runner = scenario.build();
    assert!(activate(&mut runner, door, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::PayCost { .. } => Some(GameAction::SelectCards { cards: vec![bear] }),
        WaitingFor::SearchChoice { cards, .. } => {
            assert_eq!(cards, &vec![shelf[2]]);
            Some(GameAction::SelectCards {
                cards: vec![shelf[2]],
            })
        }
        WaitingFor::OptionalEffectChoice { .. } => accept(),
        WaitingFor::CastOffer { .. } => Some(GameAction::GraveyardPaidCastChoice {
            choice: engine::types::actions::CastChoice::Cast,
        }),
        _ => None,
    });
    assert_eq!(zone(&runner, bear), Zone::Graveyard);
    assert_eq!(zone(&runner, shelf[2]), Zone::Battlefield, "it was cast");
}

// ---------------------------------------------------------------------------
// Dreams of Steel and Oil, Agonizing Remorse
// ---------------------------------------------------------------------------

const DREAMS: &str = "Target opponent reveals their hand. You choose an artifact or creature card from it, then choose an artifact or creature card from their graveyard. Exile the chosen cards.";
const REMORSE: &str = "Target opponent reveals their hand. You choose a nonland card from it or a card from their graveyard. Exile that card. You lose 1 life.";

/// CR 608.2d: uma escolha na mão e outra no cemitério do oponente, só de artefatos e criaturas.
#[test]
fn dreams_of_steel_and_oil_takes_one_from_each_zone() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let held = scenario.add_creature_to_hand(P2, "Quiet Bear", 2, 2).id();
    let charm = scenario.add_spell_to_hand(P2, "Quiet Charm", true).id();
    let buried = scenario
        .add_spell_to_graveyard(P2, "Quiet Relic", false)
        .as_artifact()
        .id();
    let spent = scenario
        .add_spell_to_graveyard(P2, "Quiet Verse", false)
        .id();
    let dreams = scenario
        .add_spell_to_hand_from_oracle(P0, "Dreams of Steel and Oil", false, DREAMS)
        .id();
    let mut runner = scenario.build();
    let mut offers = vec![];
    cast(&mut runner, dreams);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Player(P2)),
        WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
            assert_eq!(*player, P0);
            offers.push(cards.clone());
            Some(GameAction::SelectCards {
                cards: vec![cards[0]],
            })
        }
        _ => None,
    });
    assert!(offers
        .iter()
        .flatten()
        .all(|id| [held, buried].contains(id)));
    assert_eq!([held, buried].map(|id| zone(&runner, id)), [Zone::Exile; 2]);
    assert_eq!(zone(&runner, charm), Zone::Hand);
    assert_eq!(zone(&runner, spent), Zone::Graveyard);
}

/// A escolha é uma só, entre a mão (menos terrenos) e o cemitério.
#[test]
fn agonizing_remorse_offers_hand_and_graveyard_together() {
    for from_hand in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let charm = scenario.add_spell_to_hand(P1, "Quiet Charm", true).id();
        let meadow = scenario.add_land_to_hand(P1, "Quiet Meadow").id();
        let buried = scenario
            .add_spell_to_graveyard(P1, "Quiet Verse", false)
            .id();
        let remorse = scenario
            .add_spell_to_hand_from_oracle(P0, "Agonizing Remorse", false, REMORSE)
            .id();
        let mut runner = scenario.build();
        let pick = if from_hand { charm } else { buried };
        cast(&mut runner, remorse);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Player(P1)),
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                assert!(cards.contains(&charm) && cards.contains(&buried));
                assert!(!cards.contains(&meadow));
                Some(GameAction::SelectCards { cards: vec![pick] })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, pick), Zone::Exile);
        assert_eq!(runner.life(P0), 19);
    }
}

// ---------------------------------------------------------------------------
// Creeping Dread
// ---------------------------------------------------------------------------

const DREAD: &str = "At the beginning of your upkeep, each player discards a card. Each opponent who discarded a card that shares a card type with the card you discarded loses 3 life. (Players reveal the discarded cards simultaneously.)";

/// CR 205.2a: só perde vida quem descartou uma carta com um tipo em comum com a sua.
#[test]
fn creeping_dread_hurts_who_matches_your_discard() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_enchantment_from_oracle(P0, "Creeping Dread", DREAD);
    let bear = scenario.add_creature_to_hand(P0, "Quiet Bear", 2, 2).id();
    let elk = scenario.add_creature_to_hand(P1, "Quiet Elk", 2, 2).id();
    let charm = scenario.add_spell_to_hand(P2, "Quiet Charm", true).id();
    let mut runner = scenario.build();
    let chosen = [bear, elk, charm];
    play_until(
        &mut runner,
        |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > 1,
        |runner| match &runner.state().waiting_for {
            WaitingFor::DiscardChoice { cards, .. }
            | WaitingFor::EffectZoneChoice { cards, .. } => {
                let card = chosen
                    .iter()
                    .copied()
                    .find(|id| cards.contains(id))
                    .unwrap_or(cards[0]);
                Some(GameAction::SelectCards { cards: vec![card] })
            }
            _ => None,
        },
    );
    assert_eq!(chosen.map(|id| zone(&runner, id)), [Zone::Graveyard; 3]);
    assert_eq!([P0, P1, P2].map(|player| runner.life(player)), [20, 17, 20]);
}

// ---------------------------------------------------------------------------
// Equipoise
// ---------------------------------------------------------------------------

const EQUIPOISE: &str = "At the beginning of your upkeep, for each land target player controls in excess of the number you control, choose a land that player controls, then the chosen permanents phase out. Repeat this process for artifacts and creatures. (While they're phased out, they're treated as though they don't exist. They phase in before that player untaps during their next untap step.)";

/// CR 702.26a: sai de fase o excesso de cada tipo; onde você tem mais, nada acontece.
#[test]
fn equipoise_phases_out_the_excess_of_each_type() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_enchantment_from_oracle(P0, "Equipoise", EQUIPOISE);
    scenario.add_basic_land(P0, ManaColor::White);
    let lands: Vec<ObjectId> = (0..3)
        .map(|_| scenario.add_basic_land(P2, ManaColor::Green))
        .collect();
    for name in ["A", "B"] {
        scenario.add_creature(P0, &format!("Quiet Guard {name}"), 1, 1);
    }
    let bear = scenario.add_creature(P2, "Quiet Bear", 2, 2).id();
    let relic = scenario
        .add_artifact_from_oracle(P2, "Quiet Relic", "")
        .id();
    let other = scenario.add_artifact_from_oracle(P1, "Quiet Idol", "").id();
    let mut runner = scenario.build();
    play_until(
        &mut runner,
        |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > 1,
        |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => aim(TargetRef::Player(P2)),
            WaitingFor::ChooseObjectsSelection {
                player,
                eligible,
                min,
                max,
                ..
            } => {
                assert_eq!((*player, *min), (P0, max.unwrap_or(0)));
                assert!(eligible.iter().all(|target| lands
                    .iter()
                    .any(|id| *target == TargetRef::Object(*id))
                    || *target == TargetRef::Object(relic)));
                Some(GameAction::SelectTargets {
                    targets: eligible[..*min as usize].to_vec(),
                })
            }
            _ => None,
        },
    );
    let gone = |id: ObjectId| runner.state().objects[&id].is_phased_out();
    assert_eq!(
        lands.iter().map(|id| gone(*id)).collect::<Vec<_>>(),
        [true, true, false]
    );
    assert!(gone(relic), "one artifact against none");
    assert!(!gone(bear), "fewer creatures than you");
    assert!(!gone(other), "another player");
}

// ---------------------------------------------------------------------------
// Sahir, Visitor in Darkness
// ---------------------------------------------------------------------------

const SAHIR: &str = "Eminence — At the beginning of your upkeep, Sahir deals 1 damage to you. This ability triggers only if Sahir is in the command zone or on the battlefield.\nWhenever a source you control deals exactly 1 damage to you and whenever a spell or ability you control causes you to lose exactly 1 life, put a +1/+1 counter on Sahir. If this is the second time this ability has resolved this turn, draw a card.";

/// CR 119.3 + CR 120.3a: dano de 1 e perda de 1 contam juntos na mesma habilidade; dois de dano,
/// a perda causada pelo oponente e a vida paga como custo não contam.
#[test]
fn sahir_counts_damage_and_loss_as_one_ability() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let sahir = scenario
        .add_creature_from_oracle(P0, "Sahir, Visitor in Darkness", 3, 3, SAHIR)
        .id();
    let mut spell = |player: PlayerId, name: &str, text: &str| {
        scenario
            .add_spell_to_hand_from_oracle(player, name, true, text)
            .id()
    };
    let ping = spell(P0, "Quiet Ping", "Quiet Ping deals 1 damage to you.");
    let bleed = spell(P0, "Quiet Bleed", "You lose 1 life.");
    let sting = spell(P0, "Quiet Sting", "Quiet Sting deals 2 damage to you.");
    let curse = spell(P1, "Quiet Curse", "Each opponent loses 1 life.");
    let well = scenario
        .add_artifact_from_oracle(P0, "Quiet Well", "Pay 1 life: Scry 1.")
        .id();
    let mut runner = scenario.build();
    let plus = CounterType::Plus1Plus1;
    let cards = |runner: &GameRunner| runner.state().players[0].library.len();
    let answer = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::ScryChoice { cards, .. } => Some(GameAction::SelectCards {
            cards: cards.clone(),
        }),
        _ => None,
    };
    cast(&mut runner, sting);
    settle(&mut runner, answer);
    assert!(activate(&mut runner, well, 0));
    settle(&mut runner, answer);
    runner.act(GameAction::PassPriority).expect("passes");
    cast(&mut runner, curse);
    settle(&mut runner, answer);
    assert_eq!(counters(&runner, sahir, &plus), 0);
    let library = cards(&runner);
    if runner.state().phase != Phase::PreCombatMain {
        panic!("still the main phase");
    }
    cast(&mut runner, ping);
    settle(&mut runner, answer);
    assert_eq!(counters(&runner, sahir, &plus), 1);
    assert_eq!(cards(&runner), library);
    cast(&mut runner, bleed);
    settle(&mut runner, answer);
    assert_eq!(counters(&runner, sahir, &plus), 2);
    assert_eq!(cards(&runner), library - 1, "the second time draws");
}

// ---------------------------------------------------------------------------
// Invasion Plans
// ---------------------------------------------------------------------------

const PLANS: &str = "All creatures block each combat if able.\nThe attacking player chooses how each creature blocks each combat.";

/// CR 509.1a: quem ataca escolhe os bloqueios, no combate de qualquer jogador.
#[test]
fn invasion_plans_hands_the_blocks_to_the_attacker() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    scenario.add_enchantment_from_oracle(P1, "Invasion Plans", PLANS);
    let attackers = [
        scenario.add_creature(P0, "Quiet Bear", 2, 2).id(),
        scenario.add_creature(P0, "Quiet Giant", 5, 5).id(),
    ];
    let wall = scenario.add_creature(P1, "Quiet Wall", 0, 4).id();
    let mut runner = scenario.build();
    to_attack(&mut runner, P0);
    attack(
        &mut runner,
        attackers
            .iter()
            .map(|id| (*id, AttackTarget::Player(P1)))
            .collect(),
    );
    let mut declared_by = None;
    play_until(
        &mut runner,
        at(P0, Phase::PostCombatMain),
        |runner| match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers {
                player,
                declaring_for,
                ..
            } => {
                declared_by = Some((*player, *declaring_for));
                Some(GameAction::DeclareBlockers {
                    assignments: vec![(wall, attackers[1])],
                })
            }
            _ => None,
        },
    );
    let (decider, _) = declared_by.expect("blocks were declared");
    assert_eq!(decider, P0, "the attacking player decides");
    assert_eq!(zone(&runner, wall), Zone::Graveyard);
    assert_eq!(runner.life(P1), 18);
}

// ---------------------------------------------------------------------------
// Eye of the Storm
// ---------------------------------------------------------------------------

const STORM: &str = "Whenever a player casts an instant or sorcery card, exile it. Then that player copies each instant or sorcery card exiled with this enchantment. For each copy, the player may cast the copy without paying its mana cost.";

/// CR 707.12: cada carta conjurada entra na tempestade, e quem conjurou conjura cópias de todas;
/// as cópias não são cartas e não disparam de novo.
#[test]
fn eye_of_the_storm_lets_each_caster_copy_every_exiled_card() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    scenario.add_enchantment_from_oracle(P0, "Eye of the Storm", STORM);
    let gain = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Balm", true, "You gain 3 life.")
        .id();
    let theirs = scenario
        .add_spell_to_hand_from_oracle(P1, "Quiet Salve", true, "You gain 5 life.")
        .id();
    let mut runner = scenario.build();
    let mut offers = vec![];
    let mut answer = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
            offers.push((*player, cards.len()));
            Some(GameAction::SelectCards {
                cards: cards.clone(),
            })
        }
        WaitingFor::OptionalEffectChoice { .. } => accept(),
        _ => None,
    };
    cast(&mut runner, gain);
    settle(&mut runner, &mut answer);
    assert_eq!(zone(&runner, gain), Zone::Exile);
    assert_eq!(
        (runner.life(P0), runner.life(P1)),
        (23, 20),
        "only the copy resolved"
    );
    runner.act(GameAction::PassPriority).expect("passes");
    cast(&mut runner, theirs);
    settle(&mut runner, &mut answer);
    assert_eq!(zone(&runner, theirs), Zone::Exile);
    assert_eq!(
        (runner.life(P0), runner.life(P1)),
        (23, 28),
        "both copies are theirs"
    );
    assert_eq!(offers, vec![(P0, 1), (P1, 2)]);
}

// ---------------------------------------------------------------------------
// Mages' Contest, Illicit Auction, Pain's Reward
// ---------------------------------------------------------------------------

const CONTEST: &str = "You and target spell's controller bid life. You start the bidding with a bid of 1. In turn order, each player may top the high bid. The bidding ends if the high bid stands. The high bidder loses life equal to the high bid. If you win the bidding, counter that spell.";
const AUCTION: &str = "Each player may bid life for control of target creature. You start the bidding with a bid of 0. In turn order, each player may top the high bid. The bidding ends if the high bid stands. The high bidder loses life equal to the high bid and gains control of the creature. (This effect lasts indefinitely.)";
const REWARD: &str = "Each player may bid life. You start the bidding with a bid of any number. In turn order, each player may top the high bid. The bidding ends if the high bid stands. The high bidder loses life equal to the high bid and draws four cards.";

/// Responde aos lances na ordem dada e devolve quem foi perguntado.
fn bid(runner: &mut GameRunner, bids: &[&str], target: Option<TargetRef>) -> Vec<PlayerId> {
    let mut bids = bids.iter();
    let mut asked = vec![];
    settle(runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(target.clone().expect("a target")),
        WaitingFor::NamedChoice {
            player, options, ..
        } => {
            asked.push(*player);
            let bid = bids.next().expect("one more bid").to_string();
            assert!(options.contains(&bid), "{bid} among {options:?}");
            Some(GameAction::ChooseOption { choice: bid })
        }
        _ => None,
    });
    assert!(bids.next().is_none(), "every bid was asked for");
    asked
}

/// CR 608.2d: só você e o controlador da mágica dão lances; ganhando você, ela é anulada.
#[test]
fn mages_contest_counters_only_if_you_win() {
    for (bids, lives) in [
        (vec!["3", "4", "Pass"], [16, 20]),
        (vec!["3", "Pass"], [20, 19]),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let contest = scenario
            .add_spell_to_hand_from_oracle(P0, "Mages' Contest", true, CONTEST)
            .id();
        let balm = scenario
            .add_spell_to_hand_from_oracle(P2, "Quiet Balm", true, "You gain 2 life.")
            .id();
        let mut runner = scenario.build();
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P2),
            |_| None,
        );
        cast(&mut runner, balm);
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
            |_| None,
        );
        cast(&mut runner, contest);
        let asked = bid(&mut runner, &bids, Some(TargetRef::Object(balm)));
        assert!(asked.iter().all(|player| [P0, P2].contains(player)));
        assert_eq!(asked[0], P2, "your opening bid is fixed");
        assert_eq!([runner.life(P0), runner.life(P2)], lives, "{bids:?}");
    }
}

/// O maior lance leva a criatura, e quem passou pode voltar enquanto houver lance maior.
#[test]
fn illicit_auction_gives_the_creature_to_the_high_bidder() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let elk = scenario.add_creature(P0, "Quiet Elk", 2, 2).id();
    let auction = scenario
        .add_spell_to_hand_from_oracle(P0, "Illicit Auction", false, AUCTION)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, auction);
    // P1 passa, P2 dá 2, P0 dá 3, P1 volta com 5 e os outros passam.
    let asked = bid(
        &mut runner,
        &["Pass", "2", "3", "5", "Pass", "Pass"],
        Some(TargetRef::Object(elk)),
    );
    assert_eq!(asked, vec![P1, P2, P0, P1, P2, P0]);
    assert_eq!(runner.state().objects[&elk].controller, P1);
    assert_eq!([P0, P1, P2].map(|player| runner.life(player)), [20, 15, 20]);
}

/// "Any number": a abertura é sua escolha; o vencedor perde a vida e compra quatro.
#[test]
fn pains_reward_opens_with_any_number() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let reward = scenario
        .add_spell_to_hand_from_oracle(P0, "Pain's Reward", false, REWARD)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, reward);
    let asked = bid(&mut runner, &["6", "Pass", "7", "Pass", "Pass"], None);
    assert_eq!(asked, vec![P0, P1, P2, P0, P1]);
    assert_eq!([P0, P1, P2].map(|player| runner.life(player)), [20, 20, 13]);
    assert_eq!(
        [0, 1, 2].map(|seat: usize| runner.state().players[seat].hand.len()),
        [0, 0, 4]
    );
}

// ---------------------------------------------------------------------------
// Lost in Thought, Volrath's Curse, Damping Engine
// ---------------------------------------------------------------------------

const LOST: &str = "Enchant creature\nEnchanted creature can't attack or block, and its activated abilities can't be activated. Its controller may exile three cards from their graveyard for that player to ignore this effect until end of turn.";
const CURSE: &str = "Enchant creature\nEnchanted creature can't attack or block, and its activated abilities can't be activated. That creature's controller may sacrifice a permanent of their choice for that player to ignore this effect until end of turn.\n{1}{U}: Return this Aura to its owner's hand.";
const DAMPING: &str = "A player who controls more permanents than each other player can't play lands or cast artifact, creature, or enchantment spells. That player may sacrifice a permanent of their choice for that player to ignore this effect until end of turn.";

/// Paga para ignorar o efeito de `source` com `cards`; falso se a ação não é oferecida.
fn ignore(runner: &mut GameRunner, source: ObjectId, cards: &[ObjectId]) -> bool {
    let offered = runner
        .act(GameAction::IgnoreStaticEffect {
            source,
            source_name: String::new(),
            cost: ManaCost::NoCost,
        })
        .is_ok();
    if offered {
        assert!(matches!(
            runner.state().waiting_for,
            WaitingFor::PayCost { .. }
        ));
        runner
            .act(GameAction::SelectCards {
                cards: cards.to_vec(),
            })
            .expect("pays");
    }
    offered
}

/// CR 116.2d: só o controlador da criatura paga, e só até o fim do turno.
#[test]
fn lost_in_thought_lets_go_for_three_cards_from_the_graveyard() {
    for (name, text, graves) in [("Lost in Thought", LOST, 3), ("Volrath's Curse", CURSE, 0)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let elk = scenario
            .add_creature_from_oracle(P0, "Quiet Elk", 2, 2, "{0}: You gain 1 life.")
            .id();
        let spare = scenario.add_basic_land(P0, ManaColor::Green);
        let aura = scenario
            .add_enchantment_from_oracle(P1, name, text)
            .with_subtypes(vec!["Aura"])
            .id();
        let buried: Vec<ObjectId> = (0..graves)
            .map(|index| {
                scenario
                    .add_spell_to_graveyard(P0, &format!("Quiet Verse {index}"), false)
                    .id()
            })
            .collect();
        let mut runner = scenario.build();
        engine::game::effects::attach::attach_to(runner.state_mut(), aura, elk);
        let price = if graves > 0 {
            buried.clone()
        } else {
            vec![spare]
        };
        assert!(!activate(&mut runner, elk, 0), "{name} holds it");
        assert!(ignore(&mut runner, aura, &price));
        assert!(!ignore(&mut runner, aura, &price), "once is enough");
        assert!(activate(&mut runner, elk, 0), "{name} is ignored");
        settle(&mut runner, |_| None);
        assert_eq!(runner.life(P0), 21);
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(elk, AttackTarget::Player(P1))]);
        play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
        assert_eq!(runner.life(P1), 18);
        let gone = if graves > 0 {
            Zone::Exile
        } else {
            Zone::Graveyard
        };
        assert!(price.iter().all(|id| zone(&runner, *id) == gone));
        let turn = runner.state().turn_number;
        play_until(
            &mut runner,
            |runner| at(P0, Phase::PreCombatMain)(runner) && runner.state().turn_number > turn,
            |_| None,
        );
        assert!(
            !activate(&mut runner, elk, 0),
            "the next turn it holds again"
        );
    }
}

/// CR 305.1 + CR 601.3: quem tem mais permanentes não baixa terreno nem conjura artefato,
/// criatura ou encantamento, até sacrificar uma permanente; instantâneos seguem livres.
#[test]
fn damping_engine_binds_the_player_ahead_until_they_pay() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let damping = scenario
        .add_artifact_from_oracle(P1, "Damping Engine", DAMPING)
        .id();
    let relics: Vec<ObjectId> = (0..3)
        .map(|index| {
            scenario
                .add_artifact_from_oracle(P0, &format!("Quiet Relic {index}"), "")
                .id()
        })
        .collect();
    let bear = scenario.add_creature_to_hand(P0, "Quiet Bear", 2, 2).id();
    let balm = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Balm", true, "You gain 2 life.")
        .id();
    let meadow = scenario.add_land_to_hand(P0, "Quiet Meadow").id();
    let mut runner = scenario.build();
    let try_cast = |runner: &mut GameRunner, id: ObjectId| {
        let card_id = runner.state().objects[&id].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: id,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_ok()
    };
    let try_land = |runner: &mut GameRunner| {
        let card_id = runner.state().objects[&meadow].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: meadow,
                card_id,
            })
            .is_ok()
    };
    assert!(!try_cast(&mut runner, bear));
    assert!(!try_land(&mut runner));
    assert!(try_cast(&mut runner, balm));
    settle(&mut runner, |_| None);
    assert_eq!(runner.life(P0), 22);
    // Ainda na frente depois de pagar (2 a 1), mas ignorando o efeito.
    assert!(ignore(&mut runner, damping, &relics[..1]));
    assert!(try_land(&mut runner));
    assert!(try_cast(&mut runner, bear));
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, bear), Zone::Battlefield);
    assert_eq!(zone(&runner, relics[0]), Zone::Graveyard);
}

/// CR 108.2: "casts a card" vale para qualquer card (Spellweaver Helix), e o "card" de outra
/// frase não muda a mágica que dispara (Thought Prison).
#[test]
fn casting_a_card_is_read_whole() {
    use engine::types::ability::{FilterProp, TargetFilter};
    use engine::types::triggers::TriggerMode;
    for (name, text, by_card) in [
        (
            "Spellweaver Helix",
            "Whenever a player casts a card, if it has the same name as one of the cards exiled with this artifact, you may copy the other. If you do, you may cast the copy without paying its mana cost.",
            true,
        ),
        (
            "Thought Prison",
            "Whenever a player casts a spell that shares a color or mana value with the exiled card, this artifact deals 2 damage to that player.",
            false,
        ),
    ] {
        let parsed = engine::parser::oracle::parse_oracle_text(
            text,
            name,
            &[],
            &["Artifact".to_string()],
            &[],
        );
        let trigger = &parsed.triggers[0];
        assert_eq!(trigger.mode, TriggerMode::SpellCast, "{name}");
        let Some(TargetFilter::Typed(cast)) = &trigger.valid_card else {
            panic!("{name}: {:?}", trigger.valid_card);
        };
        assert_eq!(
            cast.properties.contains(&FilterProp::RepresentedByCard),
            by_card,
            "{name}"
        );
    }
}
