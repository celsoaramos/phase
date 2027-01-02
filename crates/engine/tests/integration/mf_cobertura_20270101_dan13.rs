//! Cobertura de cartas, 01/01/2027: custos de virar criaturas, escolhas de cada jogador,
//! processos repetidos e proteção do que foi conjurado no turno.

use engine::game::combat::AttackTarget;
use engine::game::deck_loading::DeckEntry;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::{GameAction, UnlessCostBranch};
use engine::types::card_type::Supertype;
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;
use engine::types::game_state::{CastPaymentMode, ExileLink, ExileLinkKind, WaitingFor};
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

// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Game of Chaos
// ---------------------------------------------------------------------------

const CHAOS: &str = "Flip a coin. If you win the flip, you gain 1 life and target opponent loses 1 life, and you decide whether to flip again. If you lose the flip, you lose 1 life and that opponent gains 1 life, and that player decides whether to flip again. Double the life stakes with each flip.";

/// CR 705.2 + CR 608.2d: cada moeda vale o dobro da anterior e quem a ganhou decide se há outra;
/// o terceiro jogador não entra na conta.
#[test]
fn game_of_chaos_doubles_the_stake_and_asks_the_winner() {
    let (mut wins, mut losses) = (0, 0);
    for seed in 0..12 {
        let mut scenario = GameScenario::new_n_player(3, seed);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let chaos = scenario
            .add_spell_to_hand_from_oracle(P0, "Game of Chaos", false, CHAOS)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, chaos);
        let (mut mine, mut theirs, mut stake, mut flips) = (20, 20, 1, 0);
        for _ in 0..60 {
            let waiting = runner.state().waiting_for.clone();
            let asked = match &waiting {
                WaitingFor::OptionalEffectChoice { player, .. } => Some(*player),
                _ => None,
            };
            let action = match &waiting {
                _ if quiet(&runner) => break,
                WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                    GameAction::PassPriority
                }
                WaitingFor::TargetSelection { .. } => aim(TargetRef::Player(P1)).expect("a target"),
                WaitingFor::OptionalEffectChoice { .. } => {
                    GameAction::DecideOptionalEffect { accept: flips < 3 }
                }
                other => panic!("unexpected prompt: {other:?}"),
            };
            let result = runner.act(action).expect("legal");
            let mut last = None;
            for event in &result.events {
                if let GameEvent::CoinFlipped { won, .. } = event {
                    let swing = if *won { stake } else { -stake };
                    mine += swing;
                    theirs -= swing;
                    stake *= 2;
                    flips += 1;
                    last = Some(*won);
                }
            }
            if let Some(won) = last {
                *(if won { &mut wins } else { &mut losses }) += 1;
                let WaitingFor::OptionalEffectChoice { player, .. } = &runner.state().waiting_for
                else {
                    panic!("somebody decides after a flip, asked before: {asked:?}");
                };
                assert_eq!(*player, if won { P0 } else { P1 });
            }
            let life = |player: PlayerId| runner.state().players[usize::from(player.0)].life;
            assert_eq!([life(P0), life(P1), life(P2)], [mine, theirs, 20]);
        }
        assert_eq!(flips, 3, "the third winner stops the game");
    }
    assert!(wins > 0 && losses > 0, "both results were seen");
}

// ---------------------------------------------------------------------------
// Wretched Bonemass
// ---------------------------------------------------------------------------

const BONEMASS: &str = "Wretched Bonemass's power and toughness are each equal to the total power of the exiled cards used to craft it.\nThis creature has flying as long as an exiled card used to craft it has flying. The same is true for first strike, double strike, deathtouch, haste, hexproof, indestructible, lifelink, menace, protection, reach, trample, and vigilance.";

/// CR 702.167c + CR 613.4a: só contam as cartas exiladas para fabricá-lo, na força e nas
/// palavras-chave.
#[test]
fn wretched_bonemass_reads_the_cards_that_crafted_it() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bonemass = scenario
        .add_creature_from_oracle(P0, "Wretched Bonemass", 0, 0, BONEMASS)
        .id();
    let flier = scenario
        .add_creature_to_exile(P0, "Quiet Hawk", 3, 1)
        .flying()
        .id();
    let plain = scenario.add_creature_to_exile(P0, "Quiet Bear", 2, 2).id();
    scenario
        .add_creature_to_exile(P0, "Quiet Snake", 5, 5)
        .deathtouch();
    let mut runner = scenario.build();
    for exiled_id in [flier, plain] {
        runner.state_mut().exile_links.push(ExileLink {
            exiled_id,
            source_id: bonemass,
            kind: ExileLinkKind::CraftMaterial,
            supplier: None,
        });
    }
    evaluate_layers(runner.state_mut());
    let object = &runner.state().objects[&bonemass];
    assert_eq!((object.power, object.toughness), (Some(5), Some(5)));
    assert!(object.has_keyword(&Keyword::Flying));
    assert!(!object.has_keyword(&Keyword::Deathtouch));
}

// ---------------------------------------------------------------------------
// Explosive Singularity
// ---------------------------------------------------------------------------

const SINGULARITY: &str = "As an additional cost to cast this spell, you may tap any number of untapped creatures you control. This spell costs {1} less to cast for each creature tapped this way.\nExplosive Singularity deals 10 damage to any target.";

/// CR 601.2b + CR 601.2f: cada criatura virada tira {1}; sem virar nenhuma, o custo é cheio.
#[test]
fn explosive_singularity_costs_one_less_for_each_creature_tapped() {
    for (tapped, generic, casts) in [(2, 6, true), (2, 5, false), (0, 8, true), (0, 7, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let singularity = scenario
            .add_spell_to_hand_from_oracle(P0, "Explosive Singularity", false, SINGULARITY)
            .with_mana_cost(mana(8, vec![ManaCostShard::Red, ManaCostShard::Red]))
            .id();
        let bears: Vec<ObjectId> = (0..3)
            .map(|index| {
                scenario
                    .add_creature(P0, &format!("Quiet Bear {index}"), 2, 2)
                    .id()
            })
            .collect();
        let mut purse = colorless(generic);
        purse.extend(pool(ManaType::Red, 2));
        scenario.with_mana_pool(P0, purse);
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&singularity].card_id;
        let mut outcome = runner.act(GameAction::CastSpell {
            object_id: singularity,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        });
        for _ in 0..12 {
            if outcome.is_err() || quiet(&runner) {
                break;
            }
            outcome = match runner.state().waiting_for.clone() {
                WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                    runner.act(GameAction::PassPriority)
                }
                WaitingFor::TargetSelection { .. } => {
                    runner.act(aim(TargetRef::Player(P1)).expect("a target"))
                }
                WaitingFor::OptionalCostChoice { .. } => {
                    runner.act(GameAction::DecideOptionalCost {
                        index: usize::from(tapped == 0),
                    })
                }
                WaitingFor::PayCost { .. } => runner.act(GameAction::SelectCards {
                    cards: bears[..tapped].to_vec(),
                }),
                other => panic!("unexpected prompt: {other:?}"),
            };
        }
        assert_eq!(
            runner.life(P1) == 10,
            casts,
            "{tapped} tapped, {generic} generic: {outcome:?}"
        );
        if casts {
            let down = bears
                .iter()
                .filter(|bear| runner.state().objects[bear].tapped)
                .count();
            assert_eq!(down, tapped);
        }
    }
}

// ---------------------------------------------------------------------------
// Waterbending Lesson
// ---------------------------------------------------------------------------

const LESSON: &str = "Draw three cards. Then discard a card unless you waterbend {2}. (While paying a waterbend cost, you can tap your artifacts and creatures to help. Each one pays for {1}.)";

/// CR 118.12 + CR 701.67a: virar um artefato ajuda a pagar; quem não paga descarta.
#[test]
fn waterbending_lesson_discards_unless_you_waterbend() {
    for (taps, mana, hand) in [(2, 0, 3), (1, 1, 3), (0, 0, 2)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let lesson = scenario
            .add_spell_to_hand_from_oracle(P0, "Waterbending Lesson", false, LESSON)
            .id();
        let relics: Vec<ObjectId> = (0..2)
            .map(|index| {
                scenario
                    .add_artifact_from_oracle(P0, &format!("Quiet Relic {index}"), "")
                    .id()
            })
            .collect();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(mana));
        cast(&mut runner, lesson);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::UnlessPaymentChooseCost { costs, .. } => {
                assert_eq!(costs.len(), 3);
                Some(GameAction::ChooseUnlessCostBranch {
                    choice: if hand == 3 {
                        UnlessCostBranch::Pay { index: taps }
                    } else {
                        UnlessCostBranch::Decline
                    },
                })
            }
            WaitingFor::PayCost { choices, .. } => Some(GameAction::SelectCards {
                cards: choices[..taps].to_vec(),
            }),
            WaitingFor::DiscardChoice { cards, .. } => Some(GameAction::SelectCards {
                cards: cards[..1].to_vec(),
            }),
            _ => None,
        });
        assert_eq!(names(&runner, P0, Zone::Hand).len(), hand);
        let down = relics
            .iter()
            .filter(|relic| runner.state().objects[relic].tapped)
            .count();
        assert_eq!(down, taps);
        assert!(runner.state().players[0].mana_pool.is_empty());
    }
}

// ---------------------------------------------------------------------------
// Turtle Tracks
// ---------------------------------------------------------------------------

const TRACKS: &str = "Any number of target players may each search their library for a basic land card, put it onto the battlefield under their control, then shuffle.";

/// CR 115.1d + CR 701.23a: só os jogadores escolhidos procuram, cada um decide por si e a
/// floresta entra sob o controle dele.
#[test]
fn turtle_tracks_lets_each_chosen_player_search() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let forests: Vec<ObjectId> = [P0, P1, P2]
        .iter()
        .map(|player| {
            scenario
                .add_land_to_library_top(*player, "Forest")
                .with_subtypes(vec!["Forest"])
                .id()
        })
        .collect();
    let tracks = scenario
        .add_spell_to_hand_from_oracle(P0, "Turtle Tracks", false, TRACKS)
        .id();
    let mut runner = scenario.build();
    for forest in &forests {
        let object = runner.state_mut().objects.get_mut(forest).expect("a card");
        object.card_types.supertypes = vec![Supertype::Basic];
        object.base_card_types = object.card_types.clone();
    }
    cast(&mut runner, tracks);
    let mut chosen = vec![TargetRef::Player(P0), TargetRef::Player(P2)].into_iter();
    let mut asked = Vec::new();
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: chosen.next(),
        }),
        WaitingFor::OptionalEffectChoice { player, .. } => {
            asked.push(*player);
            accept()
        }
        WaitingFor::SearchChoice { cards, .. } => Some(GameAction::SelectCards {
            cards: cards[..1].to_vec(),
        }),
        _ => None,
    });
    assert_eq!(asked, [P0, P2]);
    assert_eq!(zone(&runner, forests[0]), Zone::Battlefield);
    assert_eq!(zone(&runner, forests[1]), Zone::Library);
    assert_eq!(zone(&runner, forests[2]), Zone::Battlefield);
    assert_eq!(runner.state().objects[&forests[2]].controller, P2);
}

// ---------------------------------------------------------------------------
// Sculpted Sunburst
// ---------------------------------------------------------------------------

const SUNBURST: &str = "Choose a creature you control, then each opponent chooses a creature they control with equal or lesser power. If you chose a creature this way, exile each creature not chosen by any player this way.";

/// CR 608.2d: cada oponente só pode poupar uma criatura de força igual ou menor que a sua; sem
/// criatura sua, nada é exilado.
#[test]
fn sculpted_sunburst_spares_one_creature_of_each_player() {
    for yours in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let sunburst = scenario
            .add_spell_to_hand_from_oracle(P0, "Sculpted Sunburst", false, SUNBURST)
            .id();
        let mut mine = Vec::new();
        if yours {
            mine.push(scenario.add_creature(P0, "Quiet Ox", 3, 3).id());
            mine.push(scenario.add_creature(P0, "Quiet Cub", 1, 1).id());
        }
        let small = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
        let big = scenario.add_creature(P1, "Quiet Giant", 5, 5).id();
        let only_big = scenario.add_creature(P2, "Quiet Wurm", 6, 6).id();
        let mut runner = scenario.build();
        cast(&mut runner, sunburst);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                let pick = if *player == P0 { mine[0] } else { small };
                assert!(!cards.contains(&big) && !cards.contains(&only_big));
                Some(GameAction::SelectCards { cards: vec![pick] })
            }
            _ => None,
        });
        if yours {
            assert_eq!(zone(&runner, mine[0]), Zone::Battlefield);
            assert_eq!(zone(&runner, mine[1]), Zone::Exile);
            assert_eq!(zone(&runner, small), Zone::Battlefield);
            assert_eq!(zone(&runner, big), Zone::Exile);
            assert_eq!(zone(&runner, only_big), Zone::Exile);
        } else {
            for creature in [small, big, only_big] {
                assert_eq!(zone(&runner, creature), Zone::Battlefield);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Master Chef
// ---------------------------------------------------------------------------

const CHEF: &str = "Commander creatures you own have \"This creature enters with an additional +1/+1 counter on it\" and \"Other creatures you control enter with an additional +1/+1 counter on them.\"";

/// CR 614.1c + CR 702.124k: só o comandante seu dá o marcador, a ele mesmo e às outras suas.
#[test]
fn master_chef_gives_counters_through_your_commander() {
    for commander in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_enchantment_from_oracle(P0, "Master Chef", CHEF);
        libraries(&mut scenario, &[P0, P1]);
        let mut captain = scenario.add_creature_to_hand(P0, "Quiet Captain", 2, 2);
        if commander {
            captain.commander();
        }
        let captain = captain.id();
        let bear = scenario.add_creature_to_hand(P0, "Quiet Bear", 2, 2).id();
        let rival = scenario.add_creature_to_hand(P1, "Quiet Rival", 2, 2).id();
        let mut runner = scenario.build();
        let plus = CounterType::Plus1Plus1;
        cast(&mut runner, captain);
        settle(&mut runner, |_| None);
        assert_eq!(counters(&runner, captain, &plus), u32::from(commander));
        cast(&mut runner, bear);
        settle(&mut runner, |_| None);
        assert_eq!(counters(&runner, bear, &plus), u32::from(commander));
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        cast(&mut runner, rival);
        settle(&mut runner, |_| None);
        assert_eq!(counters(&runner, rival, &plus), 0);
    }
}

// ---------------------------------------------------------------------------
// Bargaining Table
// ---------------------------------------------------------------------------

const TABLE: &str = "{X}, {T}: Draw a card. X is the number of cards in an opponent's hand.";

/// CR 107.3 + CR 601.2b: X é o tamanho da mão de um oponente, não uma escolha livre.
#[test]
fn bargaining_table_costs_an_opponents_hand() {
    for (floating, works) in [(3, true), (2, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0]);
        let table = scenario
            .add_artifact_from_oracle(P0, "Bargaining Table", TABLE)
            .id();
        scenario.with_cards_in_hand(P1, &["Quiet One", "Quiet Two", "Quiet Three"]);
        scenario.with_cards_in_hand(P2, &["A", "B", "C", "D", "E"]);
        scenario.with_mana_pool(P0, colorless(floating));
        let mut runner = scenario.build();
        let started = activate(&mut runner, table, 0);
        assert_eq!(started, works);
        if works {
            // CR 601.2b + CR 602.2b: o oponente cuja mão define X é escolhido no anúncio.
            settle(&mut runner, |runner| {
                matches!(
                    runner.state().waiting_for,
                    WaitingFor::ChooseGiftRecipient { .. }
                )
                .then_some(GameAction::ChooseGiftRecipient { opponent: P1 })
            });
            assert_eq!(names(&runner, P0, Zone::Hand).len(), 1);
            assert!(runner.state().players[0].mana_pool.is_empty());
        }
    }
}

// ---------------------------------------------------------------------------
// Dream Halls
// ---------------------------------------------------------------------------

const HALLS: &str = "Rather than pay the mana cost for a spell, its controller may discard a card that shares a color with that spell.";

/// CR 118.9 + CR 105.2: qualquer jogador pode descartar uma carta que divide cor com o feitiço;
/// carta de outra cor, ou o próprio feitiço, não serve.
#[test]
fn dream_halls_trades_a_card_of_the_same_color_for_any_spell() {
    for (player, color, casts) in [
        (P0, ManaColor::Green, true),
        (P0, ManaColor::Blue, false),
        (P1, ManaColor::Green, true),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_enchantment_from_oracle(P0, "Dream Halls", HALLS);
        let balm = scenario
            .add_spell_to_hand_from_oracle(player, "Quiet Balm", true, "You gain 5 life.")
            .with_mana_cost(mana(7, vec![ManaCostShard::Green]))
            .with_color(vec![ManaColor::Green])
            .id();
        let fuel = scenario
            .add_creature_to_hand(player, "Quiet Fuel", 2, 2)
            .with_color(vec![color])
            .id();
        let mut runner = scenario.build();
        if player == P1 {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        let card_id = runner.state().objects[&balm].card_id;
        let outcome = runner.act(GameAction::CastSpell {
            object_id: balm,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        });
        assert_eq!(outcome.is_ok(), casts, "{outcome:?}");
        if !casts {
            continue;
        }
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => {
                Some(GameAction::DecideOptionalCost { index: 0 })
            }
            WaitingFor::PayCost { choices, .. } => {
                assert_eq!(choices[..], [fuel]);
                Some(GameAction::SelectCards { cards: vec![fuel] })
            }
            _ => None,
        });
        assert_eq!(runner.life(player), 25);
        assert_eq!(zone(&runner, fuel), Zone::Graveyard);
    }
}

// ---------------------------------------------------------------------------
// Emrakul, the World Anew
// ---------------------------------------------------------------------------

const EMRAKUL: &str = "When you cast this spell, gain control of all creatures target player controls.\nFlying, protection from spells and from permanents that were cast this turn\nWhen Emrakul leaves the battlefield, sacrifice all creatures you control.\nMadness—Pay six {C}.";

/// CR 702.16a + CR 702.16b: feitiços não a escolhem; permanentes conjuradas neste turno também
/// não, mas as de antes sim.
#[test]
fn emrakul_is_safe_only_from_spells_and_this_turns_permanents() {
    const WAND: &str = "{0}: Destroy target creature.";
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let emrakul = scenario
        .add_creature(P1, "Emrakul, the World Anew", 12, 12)
        .from_oracle_text_with_keywords(&["flying", "protection", "madness"], EMRAKUL)
        .id();
    let doom = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Doom", true, "Destroy target creature.")
        .id();
    let fresh = scenario
        .add_artifact_to_hand_from_oracle(P0, "Quiet Wand", WAND)
        .id();
    let old = scenario
        .add_artifact_from_oracle(P0, "Quiet Staff", WAND)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&doom].card_id;
    assert!(
        runner
            .act(GameAction::CastSpell {
                object_id: doom,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_err(),
        "a spell has no legal target"
    );
    cast(&mut runner, fresh);
    settle(&mut runner, |_| None);
    assert!(!activate(&mut runner, fresh, 0), "cast this turn");
    assert!(activate(&mut runner, old, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(emrakul)),
        _ => None,
    });
    assert_eq!(zone(&runner, emrakul), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Volo, Itinerant Scholar
// ---------------------------------------------------------------------------

const VOLO: &str = "When Volo enters, create Volo's Journal, a legendary colorless Book artifact token with hexproof and \"Whenever you cast a creature spell, note one of its creature types that hasn't been noted for Volo's Journal.\"\n{2}, {T}: Draw a card for each creature type noted for target permanent you control named Volo's Journal.\nChoose a Background";

/// CR 607.2d + CR 205.3m: cada feitiço anota um tipo ainda não anotado, e a compra conta os tipos
/// anotados no diário escolhido.
#[test]
fn volo_draws_for_each_type_noted_in_the_journal() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let volo = scenario
        .add_creature_to_hand_from_oracle(P0, "Volo, Itinerant Scholar", 2, 3, VOLO)
        .id();
    let spells: Vec<ObjectId> = [vec!["Elf", "Druid"], vec!["Elf", "Druid"], vec!["Elf"]]
        .into_iter()
        .map(|types| {
            scenario
                .add_creature_to_hand(P0, "Quiet Student", 1, 1)
                .with_subtypes(types)
                .id()
        })
        .collect();
    scenario.with_mana_pool(P0, colorless(2));
    let mut runner = scenario.build();
    cast(&mut runner, volo);
    settle(&mut runner, |_| None);
    let mut offered = Vec::new();
    for spell in spells {
        cast(&mut runner, spell);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { options, .. } => {
                offered.push(options.clone());
                Some(GameAction::ChooseOption {
                    choice: options[0].clone(),
                })
            }
            _ => None,
        });
    }
    assert_eq!(offered, [vec!["Druid", "Elf"], vec!["Elf"]]);
    play_until(&mut runner, at(P0, Phase::Upkeep), |_| None);
    give(&mut runner, P0, colorless(2));
    let hand = names(&runner, P0, Zone::Hand).len();
    let journal = runner
        .state()
        .objects
        .values()
        .find(|object| object.name == "Volo's Journal")
        .expect("the token")
        .id;
    assert!(activate(&mut runner, volo, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(journal)),
        _ => None,
    });
    assert_eq!(names(&runner, P0, Zone::Hand).len(), hand + 2);
}

// ---------------------------------------------------------------------------
// Locus of Enlightenment
// ---------------------------------------------------------------------------

const LOCUS: &str = "Locus of Enlightenment has each activated ability of the exiled cards used to craft it. You may activate each of those abilities only once each turn.\nWhenever you activate an ability that isn't a mana ability, copy it. You may choose new targets for the copy.";

/// CR 702.167c + CR 602.5b: cada habilidade das cartas usadas na fabricação vale uma vez por turno,
/// e cada ativação é copiada; a carta de fora não empresta nada.
#[test]
fn locus_of_enlightenment_borrows_each_ability_once_a_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let locus = scenario
        .add_artifact_from_oracle(P0, "Locus of Enlightenment", LOCUS)
        .id();
    let material = scenario
        .add_creature_to_exile(P0, "Quiet Healer", 1, 1)
        .from_oracle_text("{1}: You gain 3 life.")
        .id();
    scenario
        .add_creature_to_exile(P0, "Quiet Stranger", 1, 1)
        .from_oracle_text("{1}: You gain 9 life.");
    scenario.with_mana_pool(P0, colorless(3));
    let mut runner = scenario.build();
    runner.state_mut().exile_links.push(ExileLink {
        exiled_id: material,
        source_id: locus,
        kind: ExileLinkKind::CraftMaterial,
        supplier: None,
    });
    evaluate_layers(runner.state_mut());
    assert_eq!(runner.state().objects[&locus].abilities.len(), 1);
    assert!(activate(&mut runner, locus, 0));
    settle(&mut runner, |_| None);
    assert_eq!(runner.life(P0), 26, "the ability and its copy");
    assert!(!activate(&mut runner, locus, 0), "once each turn");
}

// ---------------------------------------------------------------------------
// Urgent Necropsy
// ---------------------------------------------------------------------------

const NECROPSY: &str = "As an additional cost to cast this spell, collect evidence X, where X is the total mana value of the permanents this spell targets.\nDestroy up to one target artifact, up to one target creature, up to one target enchantment, and up to one target planeswalker.";

/// CR 701.59a + CR 601.2f: a evidência pedida é a soma dos valores de mana escolhidos; com o
/// cemitério curto, o feitiço não pode ser conjurado.
#[test]
fn urgent_necropsy_collects_evidence_for_what_it_targets() {
    for (graveyard, casts) in [(5, true), (4, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let necropsy = scenario
            .add_spell_to_hand_from_oracle(P0, "Urgent Necropsy", true, NECROPSY)
            .id();
        let relic = scenario
            .add_artifact_from_oracle(P1, "Quiet Relic", "")
            .with_mana_cost(mana(2, vec![]))
            .id();
        let bear = scenario
            .add_creature(P1, "Quiet Bear", 2, 2)
            .with_mana_cost(mana(3, vec![]))
            .id();
        let evidence = scenario
            .add_creature_to_graveyard(P0, "Quiet Proof", 2, 2)
            .with_mana_cost(mana(graveyard, vec![]))
            .id();
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&necropsy].card_id;
        let mut outcome = runner.act(GameAction::CastSpell {
            object_id: necropsy,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        });
        let mut asked = 0;
        for _ in 0..16 {
            if outcome.is_err() || quiet(&runner) {
                break;
            }
            outcome = match runner.state().waiting_for.clone() {
                WaitingFor::Priority { .. } => runner.act(GameAction::PassPriority),
                WaitingFor::TargetSelection { selection, .. } => {
                    let target = [relic, bear]
                        .map(TargetRef::Object)
                        .into_iter()
                        .find(|target| selection.current_legal_targets.contains(target));
                    runner.act(GameAction::ChooseTarget { target })
                }
                WaitingFor::CollectEvidenceChoice {
                    minimum_mana_value, ..
                } => {
                    asked = minimum_mana_value;
                    runner.act(GameAction::SelectCards {
                        cards: vec![evidence],
                    })
                }
                other => panic!("unexpected prompt: {other:?}"),
            };
        }
        assert_eq!(asked, if casts { 5 } else { 0 });
        let end = if casts {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, relic), end);
        assert_eq!(zone(&runner, bear), end);
        if casts {
            assert_eq!(zone(&runner, evidence), Zone::Exile);
        }
    }
}

// ---------------------------------------------------------------------------
// Heirloom Epic
// ---------------------------------------------------------------------------

const EPIC: &str = "{4}, {T}: Draw a card. For each mana in this ability's activation cost, you may tap an untapped creature you control rather than pay that mana. Activate only as a sorcery.";

/// CR 601.2h + CR 602.2b: criaturas desviradas suas pagam o lugar do mana, mesmo recém-chegadas;
/// artefatos não ajudam.
#[test]
fn heirloom_epic_lets_creatures_pay_its_activation() {
    for (bears, floating, works) in [(3, 1, true), (4, 0, true), (2, 1, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0]);
        let epic = scenario
            .add_artifact_from_oracle(P0, "Heirloom Epic", EPIC)
            .id();
        scenario.add_artifact_from_oracle(P0, "Quiet Relic", "");
        let bears: Vec<ObjectId> = (0..bears)
            .map(|index| {
                scenario
                    .add_creature(P0, &format!("Quiet Bear {index}"), 2, 2)
                    .with_summoning_sickness()
                    .id()
            })
            .collect();
        scenario.with_mana_pool(P0, colorless(floating));
        let mut runner = scenario.build();
        assert_eq!(activate(&mut runner, epic, 0), works);
        if !works {
            continue;
        }
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ManaPayment { .. } => Some(
                bears
                    .iter()
                    .find(|bear| !runner.state().objects[bear].tapped)
                    .map_or(GameAction::PassPriority, |bear| GameAction::TapForConvoke {
                        object_id: *bear,
                        mana_type: ManaType::Colorless,
                    }),
            ),
            _ => None,
        });
        assert_eq!(names(&runner, P0, Zone::Hand).len(), 1);
        assert!(bears.iter().all(|bear| runner.state().objects[bear].tapped));
        assert!(runner.state().players[0].mana_pool.is_empty());
    }
}
