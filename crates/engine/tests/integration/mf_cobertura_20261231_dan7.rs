//! Cobertura de cartas, 31/12/2026: marcadores, histórico de objetos e efeitos que sobrevivem à fonte.

use engine::game::combat::{can_block_pair, AttackTarget};
use engine::game::effects::attach::attach_to;
use engine::game::layers::flush_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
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

fn has_subtype(runner: &GameRunner, id: ObjectId, subtype: &str) -> bool {
    runner.state().objects[&id]
        .card_types
        .subtypes
        .iter()
        .any(|s| s == subtype)
}

// ---------------------------------------------------------------------------
// Quicksilver Fountain
// ---------------------------------------------------------------------------

const FOUNTAIN: &str = "At the beginning of each player's upkeep, that player puts a flood counter on target non-Island land they control of their choice. That land is an Island for as long as it has a flood counter on it.\nAt the beginning of each end step, if all lands on the battlefield are Islands, remove all flood counters from them.";

/// CR 305.7: cada jogador inunda um terreno próprio na própria manutenção; quando todos são
/// Ilhas, os marcadores saem de todos e cada terreno volta ao que era.
#[test]
fn quicksilver_fountain_floods_every_land_then_drains() {
    let flood = parse_counter_type("flood");
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::End);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_artifact_from_oracle(P0, "Quicksilver Fountain", FOUNTAIN);
    let forest = scenario.add_basic_land(P1, ManaColor::Green);
    let swamp = scenario.add_basic_land(P2, ManaColor::Black);
    let mut runner = scenario.build();
    let choose = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::TriggerTargetSelection { player, .. } => {
            assert_eq!(*player, runner.state().active_player, "that player chooses");
            let mine = [forest, swamp]
                .into_iter()
                .find(|id| runner.state().objects[id].controller == *player)
                .expect("a land of theirs");
            Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(mine)),
            })
        }
        _ => None,
    };
    play_until(&mut runner, at(P1, Phase::PostCombatMain), choose);
    assert_eq!(counters(&runner, forest, &flood), 1);
    assert!(has_subtype(&runner, forest, "Island"));
    assert!(!has_subtype(&runner, forest, "Forest"));
    assert!(has_subtype(&runner, swamp, "Swamp"));
    // O fim do turno de P1 ainda vê um Pântano.
    play_until(&mut runner, at(P2, Phase::PostCombatMain), choose);
    assert_eq!(counters(&runner, forest, &flood), 1);
    assert_eq!(counters(&runner, swamp, &flood), 1);
    // No fim do turno de P2 todos são Ilhas.
    play_until(&mut runner, at(P0, Phase::PreCombatMain), choose);
    assert_eq!(counters(&runner, forest, &flood), 0);
    assert_eq!(counters(&runner, swamp, &flood), 0);
    assert!(has_subtype(&runner, forest, "Forest"));
    assert!(has_subtype(&runner, swamp, "Swamp"));
}

// ---------------------------------------------------------------------------
// Helm of Kaldra
// ---------------------------------------------------------------------------

const HELM: &str = "Equipped creature has first strike, trample, and haste.\n{1}: If you control Equipment named Helm of Kaldra, Sword of Kaldra, and Shield of Kaldra, create Kaldra, a legendary 4/4 colorless Avatar creature token. Attach those Equipment to it.\nEquip {2}";

fn kaldra(names: &[&str]) -> (GameRunner, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let helm = scenario
        .add_artifact_from_oracle(P0, "Helm of Kaldra", HELM)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut equipment = vec![helm];
    for name in names {
        equipment.push(
            scenario
                .add_artifact_from_oracle(P0, name, "Equip {4}")
                .with_subtypes(vec!["Equipment"])
                .id(),
        );
    }
    scenario.with_mana_pool(P0, colorless(1));
    let mut runner = scenario.build();
    runner.activate(helm, 0).resolve();
    (runner, equipment)
}

/// CR 201.2: precisa dos três Equipamentos nomeados; a ficha entra com os três anexados.
#[test]
fn helm_of_kaldra_needs_all_three_and_attaches_them() {
    let (runner, equipment) = kaldra(&["Sword of Kaldra", "Shield of Kaldra", "Quiet Blade"]);
    let token = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].is_token)
        .expect("Kaldra");
    let object = &runner.state().objects[&token];
    assert_eq!(object.name, "Kaldra");
    assert_eq!((object.power, object.toughness), (Some(4), Some(4)));
    assert!(object.has_keyword(&Keyword::Haste));
    for id in &equipment[..3] {
        assert!(object.attachments.contains(id), "{id:?}");
    }
    assert!(!object.attachments.contains(&equipment[3]));

    let (runner, _) = kaldra(&["Sword of Kaldra"]);
    assert!(!runner
        .state()
        .battlefield
        .iter()
        .any(|id| runner.state().objects[id].is_token));
}

// ---------------------------------------------------------------------------
// Search the City
// ---------------------------------------------------------------------------

const SEARCH: &str = "When this enchantment enters, exile the top five cards of your library.\nWhenever you play a card with the same name as one of the exiled cards, you may put one of those cards with that name into its owner's hand. Then if there are no cards exiled with this enchantment, sacrifice it. If you do, take an extra turn after this one.";

/// CR 607.2a + CR 500.7: jogar uma carta com o nome de uma exilada devolve a exilada; a última
/// a sair sacrifica o encantamento e dá um turno extra. Um nome diferente não faz nada.
#[test]
fn search_the_city_returns_matching_cards_and_pays_with_a_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let exiled: Vec<ObjectId> = ["Quiet Bolt", "Quiet Field", "Quiet Field", "Quiet Bolt"]
        .iter()
        .map(|name| scenario.add_card_to_library_top(P0, name))
        .collect();
    let fifth = scenario.add_card_to_library_top(P0, "Quiet Bolt");
    let search = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Search the City", SEARCH)
        .id();
    let field = scenario.add_land_to_hand(P0, "Quiet Field").id();
    let bolts: Vec<ObjectId> = (0..3)
        .map(|_| {
            scenario
                .add_spell_to_hand_from_oracle(P0, "Quiet Bolt", true, "You gain 1 life.")
                .id()
        })
        .collect();
    let other = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Shock", true, "You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    let answer = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::OptionalEffectChoice { .. } => {
            Some(GameAction::DecideOptionalEffect { accept: true })
        }
        WaitingFor::EffectZoneChoice { cards, .. } => Some(GameAction::SelectCards {
            cards: vec![cards[0]],
        }),
        _ => None,
    };
    cast(&mut runner, search);
    settle(&mut runner, answer);
    let mut pile = exiled.clone();
    pile.push(fifth);
    let left = |runner: &GameRunner| {
        pile.iter()
            .filter(|id| runner.state().objects[id].zone == Zone::Exile)
            .count()
    };
    assert_eq!(left(&runner), 5);
    cast(&mut runner, other);
    settle(&mut runner, answer);
    assert_eq!(left(&runner), 5, "no exiled card has that name");
    let card_id = runner.state().objects[&field].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: field,
            card_id,
        })
        .expect("land");
    settle(&mut runner, answer);
    assert_eq!(left(&runner), 4);
    assert!(exiled[1..3]
        .iter()
        .any(|id| runner.state().objects[id].zone == Zone::Hand));
    for (index, bolt) in bolts.iter().enumerate() {
        cast(&mut runner, *bolt);
        settle(&mut runner, answer);
        assert_eq!(left(&runner), 3 - index);
    }
    assert_eq!(runner.state().objects[&search].zone, Zone::Battlefield);
    // A segunda Quiet Field volta no próximo turno e fecha a pilha.
    let last = *exiled[1..3]
        .iter()
        .find(|id| runner.state().objects[id].zone == Zone::Hand)
        .expect("a returned Field");
    let turn = runner.state().turn_number;
    play_until(
        &mut runner,
        |runner| at(P0, Phase::PreCombatMain)(runner) && runner.state().turn_number > turn,
        |runner| match &runner.state().waiting_for {
            WaitingFor::DiscardToHandSize { count, .. } => {
                let keep = last;
                let cards = runner.state().players[0]
                    .hand
                    .iter()
                    .copied()
                    .filter(|id| *id != keep)
                    .take(*count)
                    .collect();
                Some(GameAction::SelectCards { cards })
            }
            _ => None,
        },
    );
    let state = runner.state_mut();
    let object = state.objects.get_mut(&last).expect("the card");
    object.card_types.core_types = vec![CoreType::Land];
    object.base_card_types = object.card_types.clone();
    let card_id = object.card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: last,
            card_id,
        })
        .expect("land");
    settle(&mut runner, answer);
    assert_eq!(left(&runner), 0);
    assert_eq!(runner.state().objects[&search].zone, Zone::Graveyard);
    let turn = runner.state().turn_number;
    play_until(
        &mut runner,
        |runner| quiet(runner) && runner.state().turn_number > turn,
        |runner| match &runner.state().waiting_for {
            WaitingFor::DiscardToHandSize { count, .. } => {
                let cards = runner.state().players[0]
                    .hand
                    .iter()
                    .copied()
                    .take(*count)
                    .collect();
                Some(GameAction::SelectCards { cards })
            }
            _ => None,
        },
    );
    assert_eq!(runner.state().active_player, P0, "the extra turn");
}

// ---------------------------------------------------------------------------
// Shape of the Wiitigo / Wiitigo
// ---------------------------------------------------------------------------

const SHAPE: &str = "Enchant creature\nWhen this Aura enters, put six +1/+1 counters on enchanted creature.\nAt the beginning of your upkeep, put a +1/+1 counter on enchanted creature if it attacked or blocked since your last upkeep. Otherwise, remove a +1/+1 counter from it.";
const WIITIGO: &str = "This creature enters with six +1/+1 counters on it.\nAt the beginning of your upkeep, put a +1/+1 counter on this creature if it has blocked or been blocked since your last upkeep. Otherwise, remove a +1/+1 counter from it.";

/// CR 503.1a + CR 508.1a: a janela vai da manutenção anterior até agora, e cobre o turno dos
/// outros jogadores.
#[test]
fn shape_of_the_wiitigo_feeds_on_combat() {
    let plus = CounterType::Plus1Plus1;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let bear = scenario.add_vanilla(P0, 2, 2);
    let foe = scenario.add_vanilla(P1, 1, 1);
    let shape = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Shape of the Wiitigo", SHAPE)
        .with_subtypes(vec!["Aura"])
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, shape);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(bear)),
        }),
        _ => None,
    });
    assert_eq!(counters(&runner, bear, &plus), 6);
    // Não lutou: perde um.
    let next = |runner: &mut GameRunner, fight: Option<PlayerId>| {
        let turn = runner.state().turn_number;
        play_until(
            runner,
            |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > turn,
            |runner| match &runner.state().waiting_for {
                WaitingFor::DeclareAttackers { player, .. } if fight == Some(*player) => {
                    let (attacker, defender) = if *player == P0 { (bear, P1) } else { (foe, P0) };
                    Some(GameAction::DeclareAttackers {
                        attacks: vec![(attacker, AttackTarget::Player(defender))],
                        bands: vec![],
                    })
                }
                WaitingFor::DeclareBlockers { player, .. } if *player == P0 => {
                    Some(GameAction::DeclareBlockers {
                        assignments: vec![(bear, foe)],
                    })
                }
                _ => None,
            },
        );
    };
    next(&mut runner, None);
    assert_eq!(counters(&runner, bear, &plus), 5);
    next(&mut runner, Some(P0));
    assert_eq!(counters(&runner, bear, &plus), 6);
    // O ataque de dois turnos atrás não conta de novo.
    next(&mut runner, None);
    assert_eq!(counters(&runner, bear, &plus), 5);
    // Bloquear no turno do oponente conta.
    next(&mut runner, Some(P1));
    assert_eq!(counters(&runner, bear, &plus), 6);
}

/// Atacar sem ser bloqueada não alimenta a Wiitigo; ser bloqueada, sim.
#[test]
fn wiitigo_wants_to_be_blocked() {
    let plus = CounterType::Plus1Plus1;
    for blocked in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let wiitigo = scenario
            .add_creature_from_oracle(P0, "Wiitigo", 0, 0, WIITIGO)
            .with_plus_counters(6)
            .id();
        let foe = scenario.add_vanilla(P1, 0, 1);
        let mut runner = scenario.build();
        let turn = runner.state().turn_number;
        play_until(
            &mut runner,
            |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > turn,
            |runner| match &runner.state().waiting_for {
                WaitingFor::DeclareAttackers { player: P0, .. } => {
                    Some(GameAction::DeclareAttackers {
                        attacks: vec![(wiitigo, AttackTarget::Player(P1))],
                        bands: vec![],
                    })
                }
                WaitingFor::DeclareBlockers { player: P1, .. } if blocked => {
                    Some(GameAction::DeclareBlockers {
                        assignments: vec![(foe, wiitigo)],
                    })
                }
                _ => None,
            },
        );
        assert_eq!(
            counters(&runner, wiitigo, &plus),
            if blocked { 7 } else { 5 },
            "blocked: {blocked}"
        );
    }
}

// ---------------------------------------------------------------------------
// Soulgorger Orgg
// ---------------------------------------------------------------------------

const ORGG: &str = "Trample\nWhen this creature enters, you lose all but 1 life.\nWhen this creature leaves the battlefield, you gain life equal to the life you lost when it entered.";

/// CR 607.2e: o que volta é o que foi perdido na entrada, não a vida perdida no turno.
#[test]
fn soulgorger_orgg_returns_the_life_it_took() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let orgg = scenario
        .add_creature_to_hand_from_oracle(P0, "Soulgorger Orgg", 6, 6, ORGG)
        .id();
    let drain = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Tithe", true, "You gain 3 life.")
        .id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Murder", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, orgg);
    settle(&mut runner, |_| None);
    assert_eq!(runner.life(P0), 1);
    assert_eq!(runner.life(P1), 20);
    cast(&mut runner, drain);
    settle(&mut runner, |_| None);
    assert_eq!(runner.life(P0), 4);
    runner.cast(kill).target_object(orgg).resolve();
    settle(&mut runner, |_| None);
    assert_eq!(runner.state().objects[&orgg].zone, Zone::Graveyard);
    assert_eq!(runner.life(P0), 23);
}

// ---------------------------------------------------------------------------
// Spiny Starfish
// ---------------------------------------------------------------------------

const STARFISH: &str = "{U}: Regenerate this creature.\nAt the beginning of each end step, if this creature regenerated this turn, create a 0/1 blue Starfish creature token for each time it regenerated this turn.";

/// CR 701.19a: conta as vezes em que o escudo substituiu a destruição; um escudo sobrando não
/// conta.
#[test]
fn spiny_starfish_counts_each_regeneration() {
    for deaths in [0, 1, 2] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let starfish = scenario
            .add_creature_from_oracle(P0, "Spiny Starfish", 0, 1, STARFISH)
            .id();
        let kills: Vec<ObjectId> = (0..deaths)
            .map(|_| {
                scenario
                    .add_spell_to_hand_from_oracle(
                        P0,
                        "Quiet Murder",
                        true,
                        "Destroy target creature.",
                    )
                    .id()
            })
            .collect();
        scenario.with_mana_pool(P0, pool(ManaType::Blue, 3));
        let mut runner = scenario.build();
        for _ in 0..3 {
            runner.activate(starfish, 0).resolve();
        }
        for kill in kills {
            runner.cast(kill).target_object(starfish).resolve();
            settle(&mut runner, |_| None);
        }
        assert_eq!(runner.state().objects[&starfish].zone, Zone::Battlefield);
        play_until(&mut runner, at(P0, Phase::End), |_| None);
        let tokens: Vec<_> = runner
            .state()
            .battlefield
            .iter()
            .filter(|id| runner.state().objects[id].is_token)
            .collect();
        assert_eq!(tokens.len(), deaths, "deaths: {deaths}");
        // O turno seguinte começa do zero.
        play_until(&mut runner, at(P1, Phase::End), |_| None);
        let after = runner
            .state()
            .battlefield
            .iter()
            .filter(|id| runner.state().objects[id].is_token)
            .count();
        assert_eq!(after, deaths);
    }
}

// ---------------------------------------------------------------------------
// Titania's Song
// ---------------------------------------------------------------------------

const SONG: &str = "Each noncreature artifact loses all abilities and becomes an artifact creature with power and toughness each equal to its mana value. If this enchantment leaves the battlefield, this effect continues until end of turn.";

/// CR 611.3b: a Song vai embora e o efeito fica até o fim do turno, também sobre artefatos que
/// entram depois.
#[test]
fn titanias_song_outlives_itself_for_the_turn() {
    let three = ManaCost::Cost {
        generic: 3,
        shards: vec![],
    };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let song = scenario
        .add_enchantment_from_oracle(P0, "Titania's Song", SONG)
        .id();
    let rock = scenario
        .add_artifact_from_oracle(P1, "Quiet Rock", "{T}: Add {C}.")
        .with_mana_cost(three.clone())
        .id();
    let late = scenario
        .add_artifact_to_hand_from_oracle(P0, "Late Rock", "{T}: Add {C}.")
        .with_mana_cost(three)
        .id();
    let shatter = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Hush", true, "Destroy target enchantment.")
        .id();
    scenario.with_mana_pool(P0, colorless(3));
    let mut runner = scenario.build();
    let animated = |runner: &GameRunner, id: ObjectId| {
        let object = &runner.state().objects[&id];
        let creature = object.card_types.core_types.contains(&CoreType::Creature);
        assert_eq!(creature, object.abilities.is_empty());
        if creature {
            assert_eq!((object.power, object.toughness), (Some(3), Some(3)));
        }
        creature
    };
    flush_layers(runner.state_mut());
    assert!(animated(&runner, rock));
    runner.cast(shatter).target_object(song).resolve();
    settle(&mut runner, |_| None);
    assert_eq!(runner.state().objects[&song].zone, Zone::Graveyard);
    assert!(animated(&runner, rock));
    cast(&mut runner, late);
    settle(&mut runner, |_| None);
    assert!(animated(&runner, late));
    play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
    assert!(!animated(&runner, rock));
    assert!(!animated(&runner, late));
}

// ---------------------------------------------------------------------------
// Trial of Agony / Retribution
// ---------------------------------------------------------------------------

const TRIAL: &str = "Choose two target creatures controlled by the same opponent. That player chooses one of those creatures. Trial of Agony deals 5 damage to that creature, and the other can't block this turn.";
const RETRIBUTION: &str = "Choose two target creatures controlled by the same opponent. That player chooses and sacrifices one of those creatures. Put a -1/-1 counter on the other.";

/// Conjura `text` nas duas criaturas de P1; P1 escolhe a primeira.
fn two_fates(name: &str, text: &str) -> (GameRunner, [ObjectId; 2], ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let theirs = [
        scenario.add_vanilla(P1, 4, 4),
        scenario.add_vanilla(P1, 4, 4),
    ];
    let third = scenario.add_vanilla(P2, 4, 4);
    scenario.add_vanilla(P2, 4, 4);
    let mine = scenario.add_vanilla(P0, 4, 4);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, name, false, text)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, spell);
    let mut announced = 0;
    let mut chosen = false;
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { selection, .. } => {
            let legal = &selection.current_legal_targets;
            assert!(!legal.contains(&TargetRef::Object(mine)));
            // A segunda tem de ser do mesmo oponente.
            assert_eq!(legal.contains(&TargetRef::Object(third)), announced == 0);
            let target = theirs[announced];
            announced += 1;
            Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(target)),
            })
        }
        WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
            assert_eq!(*player, P1, "that player chooses");
            assert_eq!(cards.len(), 2);
            chosen = true;
            Some(GameAction::SelectCards {
                cards: vec![theirs[0]],
            })
        }
        _ => None,
    });
    assert!(chosen, "that player was asked");
    (runner, theirs, mine)
}

#[test]
fn trial_of_agony_burns_one_and_disarms_the_other() {
    let (mut runner, [burned, other], mine) = two_fates("Trial of Agony", TRIAL);
    assert_eq!(runner.state().objects[&burned].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&other].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&other].damage_marked, 0);
    assert!(!can_block_pair(runner.state(), other, mine));
    play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
    assert!(can_block_pair(runner.state(), other, mine));
}

#[test]
fn retribution_sacrifices_one_and_shrinks_the_other() {
    let (runner, [lost, other], _) = two_fates("Retribution", RETRIBUTION);
    assert_eq!(runner.state().objects[&lost].zone, Zone::Graveyard);
    assert_eq!(counters(&runner, other, &CounterType::Minus1Minus1), 1);
}

// ---------------------------------------------------------------------------
// Cyclopean Tomb
// ---------------------------------------------------------------------------

const TOMB: &str = "{2}, {T}: Put a mire counter on target non-Swamp land. That land is a Swamp for as long as it has a mire counter on it. Activate only during your upkeep.\nWhen this artifact is put into a graveyard from the battlefield, at the beginning of each of your upkeeps for the rest of the game, remove all mire counters from a land that a mire counter was put onto with this artifact but that a mire counter has not been removed from with this artifact.";

/// CR 603.7b: depois que a Tomb vai para o cemitério, cada manutenção minha limpa um terreno que
/// ela marcou. Um terreno marcado por outra coisa fica como está.
#[test]
fn cyclopean_tomb_gives_the_lands_back_one_by_one() {
    let mire = parse_counter_type("mire");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Upkeep);
    libraries(&mut scenario, &[P0, P1]);
    let tomb = scenario
        .add_artifact_from_oracle(P0, "Cyclopean Tomb", TOMB)
        .id();
    let lands = [
        scenario.add_basic_land(P1, ManaColor::Green),
        scenario.add_basic_land(P1, ManaColor::Red),
        scenario.add_basic_land(P1, ManaColor::White),
    ];
    let stranger = lands[2];
    scenario.with_mana_pool(P0, colorless(4));
    let mut runner = scenario.build();
    runner.activate(tomb, 0).target_object(lands[0]).resolve();
    assert!(has_subtype(&runner, lands[0], "Swamp"));
    runner.state_mut().objects.get_mut(&tomb).unwrap().tapped = false;
    runner.activate(tomb, 0).target_object(lands[1]).resolve();
    // Um marcador posto por outra carta.
    runner
        .state_mut()
        .objects
        .get_mut(&stranger)
        .unwrap()
        .counters
        .insert(mire.clone(), 1);
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), tomb, Zone::Graveyard, &mut events);
    engine::game::triggers::process_triggers(runner.state_mut(), &events);
    let marked = |runner: &GameRunner| lands.map(|id| counters(runner, id, &mire));
    let mut answer = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::ChooseObjectsSelection {
            player, eligible, ..
        } => {
            assert_eq!(*player, P0);
            assert!(!eligible.contains(&TargetRef::Object(stranger)));
            Some(GameAction::SelectTargets {
                targets: vec![eligible[0].clone()],
            })
        }
        _ => None,
    };
    settle(&mut runner, &mut answer);
    assert_eq!(marked(&runner), [1, 1, 1]);
    for left in [1, 0, 0] {
        let turn = runner.state().turn_number;
        play_until(
            &mut runner,
            |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > turn,
            &mut answer,
        );
        let now = marked(&runner);
        assert_eq!(now[0] + now[1], left);
        assert_eq!(now[2], 1, "never the Tomb's");
    }
    assert!(has_subtype(&runner, lands[0], "Forest"));
}

// ---------------------------------------------------------------------------
// Rasputin Dreamweaver
// ---------------------------------------------------------------------------

const RASPUTIN: &str = "Rasputin enters with seven dream counters on it.\nRemove a dream counter from Rasputin: Add {C}.\nRemove a dream counter from Rasputin: Prevent the next 1 damage that would be dealt to Rasputin this turn.\nAt the beginning of your upkeep, if Rasputin started the turn untapped, put a dream counter on it.\nRasputin can't have more than seven dream counters on it.";

/// CR 502.3 + CR 704.5r: só ganha marcador se o turno começou com ele desvirado, e nunca passa
/// de sete.
#[test]
fn rasputin_dreams_only_while_rested_and_never_past_seven() {
    let dream = parse_counter_type("dream");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let rasputin = scenario
        .add_creature_to_hand_from_oracle(P0, "Rasputin Dreamweaver", 4, 1, RASPUTIN)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, rasputin);
    settle(&mut runner, |_| None);
    assert_eq!(counters(&runner, rasputin, &dream), 7);
    for _ in 0..2 {
        runner
            .act(GameAction::ActivateAbility {
                source_id: rasputin,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("mana");
    }
    assert_eq!(counters(&runner, rasputin, &dream), 5);
    let next = |runner: &mut GameRunner| {
        let turn = runner.state().turn_number;
        play_until(
            runner,
            |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > turn,
            |_| None,
        );
    };
    next(&mut runner);
    assert_eq!(counters(&runner, rasputin, &dream), 6);
    play_until(&mut runner, at(P1, Phase::End), |_| None);
    runner
        .state_mut()
        .objects
        .get_mut(&rasputin)
        .unwrap()
        .tapped = true;
    next(&mut runner);
    assert!(!runner.state().objects[&rasputin].tapped, "it untapped");
    assert_eq!(
        counters(&runner, rasputin, &dream),
        6,
        "began the turn tapped"
    );
    next(&mut runner);
    assert_eq!(counters(&runner, rasputin, &dream), 7);
    next(&mut runner);
    assert_eq!(counters(&runner, rasputin, &dream), 7);
}

// ---------------------------------------------------------------------------
// Guardian Beast
// ---------------------------------------------------------------------------

const BEAST: &str = "As long as this creature is untapped, noncreature artifacts you control can't be enchanted, they have indestructible, and other players can't gain control of them. This effect doesn't remove Auras already attached to those artifacts.";

/// CR 101.2: enquanto a Beast está desvirada ninguém toma o artefato; virada, toma. Uma Aura que
/// já estava no artefato fica.
#[test]
fn guardian_beast_guards_artifacts_only_while_untapped() {
    for tapped in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let beast = scenario
            .add_creature_from_oracle(P1, "Guardian Beast", 2, 4, BEAST)
            .id();
        let rock = scenario
            .add_artifact_from_oracle(P1, "Quiet Rock", "{T}: Add {C}.")
            .id();
        let golem = scenario
            .add_creature(P1, "Quiet Golem", 2, 2)
            .as_artifact_creature()
            .id();
        let aura = scenario
            .add_enchantment_from_oracle(P0, "Quiet Rust", "Enchant artifact")
            .with_subtypes(vec!["Aura"])
            .id();
        let steal: Vec<ObjectId> = (0..2)
            .map(|_| {
                scenario
                    .add_spell_to_hand_from_oracle(
                        P0,
                        "Quiet Theft",
                        true,
                        "Gain control of target artifact.",
                    )
                    .id()
            })
            .collect();
        let shatter = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Shatter", true, "Destroy target artifact.")
            .id();
        let mut runner = scenario.build();
        attach_to(runner.state_mut(), aura, rock);
        runner.state_mut().objects.get_mut(&beast).unwrap().tapped = tapped;
        runner.state_mut().layers_dirty.mark_full();
        flush_layers(runner.state_mut());
        assert_eq!(
            runner.state().objects[&aura].zone,
            Zone::Battlefield,
            "the Aura stays"
        );
        assert_eq!(
            runner.state().objects[&rock].has_keyword(&Keyword::Indestructible),
            !tapped
        );
        assert!(!runner.state().objects[&golem].has_keyword(&Keyword::Indestructible));
        for (spell, target) in steal.iter().zip([rock, golem]) {
            runner.cast(*spell).target_object(target).resolve();
            settle(&mut runner, |_| None);
        }
        assert_eq!(
            runner.state().objects[&rock].controller,
            if tapped { P0 } else { P1 }
        );
        assert_eq!(runner.state().objects[&golem].controller, P0);
        if !tapped {
            runner.cast(shatter).target_object(rock).resolve();
            settle(&mut runner, |_| None);
            assert_eq!(runner.state().objects[&rock].zone, Zone::Battlefield);
        }
    }
}

// ---------------------------------------------------------------------------
// Varchild's War-Riders
// ---------------------------------------------------------------------------

const WAR_RIDERS: &str = "Cumulative upkeep—Have an opponent create a 1/1 red Survivor creature token. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nTrample; rampage 1 (Whenever this creature becomes blocked, it gets +1/+1 until end of turn for each creature blocking it beyond the first.)";

/// CR 702.24a: o custo se paga uma vez por marcador de idade, e cada ficha pode ir para um
/// oponente diferente. Recusar sacrifica a criatura.
#[test]
fn war_riders_hand_survivors_to_opponents() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let riders = scenario
        .add_creature_from_oracle(P0, "Varchild's War-Riders", 3, 4, WAR_RIDERS)
        .id();
    let mut runner = scenario.build();
    let survivors = |runner: &GameRunner, player: PlayerId| {
        runner
            .state()
            .battlefield
            .iter()
            .filter(|id| {
                let object = &runner.state().objects[id];
                object.is_token && object.controller == player && object.name == "Survivor"
            })
            .count()
    };
    let mut picks = vec![P2, P1, P1];
    let mut pay = true;
    let mut next = |runner: &mut GameRunner, pay_now: bool| {
        pay = pay_now;
        let turn = runner.state().turn_number;
        play_until(
            runner,
            |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > turn,
            |runner| match &runner.state().waiting_for {
                WaitingFor::UnlessPayment { .. } => Some(GameAction::PayUnlessCost { pay }),
                WaitingFor::Priority { .. }
                | WaitingFor::DeclareAttackers { .. }
                | WaitingFor::DeclareBlockers { .. } => None,
                WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                    choice: picks.pop().expect("a pick").0.to_string(),
                }),
                other => panic!("unexpected prompt: {other:?}"),
            },
        );
    };
    next(&mut runner, true);
    assert_eq!(survivors(&runner, P1) + survivors(&runner, P2), 1);
    next(&mut runner, true);
    assert_eq!(survivors(&runner, P0), 0);
    assert_eq!(survivors(&runner, P1) + survivors(&runner, P2), 3);
    assert!(survivors(&runner, P2) >= 1, "you choose which opponent");
    next(&mut runner, false);
    assert_eq!(runner.state().objects[&riders].zone, Zone::Graveyard);
}

/// CR 702.24a: "An opponent gains 1 life" é o mesmo custo: um oponente escolhido
/// por marcador, e quem paga não perde vida.
#[test]
fn wall_of_shards_gives_life_to_a_chosen_opponent() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let wall = scenario
        .add_creature_from_oracle(
            P0,
            "Wall of Shards",
            1,
            8,
            "Defender, flying\nCumulative upkeep\u{2014}An opponent gains 1 life.",
        )
        .id();
    let mut runner = scenario.build();
    let life = |runner: &GameRunner| -> Vec<i32> {
        runner.state().players.iter().map(|p| p.life).collect()
    };
    let before = life(&runner);
    let mut picks = vec![P1, P2, P2];
    for _ in 0..2 {
        let turn = runner.state().turn_number;
        play_until(
            &mut runner,
            |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > turn,
            |runner| match &runner.state().waiting_for {
                WaitingFor::UnlessPayment { .. } => Some(GameAction::PayUnlessCost { pay: true }),
                WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                    choice: picks.pop().expect("a pick").0.to_string(),
                }),
                _ => None,
            },
        );
    }
    assert_eq!(
        life(&runner),
        vec![before[0], before[1] + 1, before[2] + 2],
        "one chosen opponent per age counter"
    );
    assert_eq!(runner.state().objects[&wall].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Uvilda, Dean of Perfection
// ---------------------------------------------------------------------------

const UVILDA: &str = "{T}: You may exile an instant or sorcery card from your hand and put three refine counters on it. It gains \"At the beginning of your upkeep, if this card is exiled, remove a refine counter from it\" and \"When the last refine counter is removed from this card, if it's exiled, you may cast it. It costs {4} less to cast this way.\"";

/// CR 601.2f: a carta sai do exílio pela própria mágica, por {4} a menos.
#[test]
fn uvilda_refines_a_spell_and_discounts_it() {
    let refine = parse_counter_type("refine");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let uvilda = scenario
        .add_creature_from_oracle(P0, "Uvilda, Dean of Perfection", 2, 2, UVILDA)
        .id();
    let island = scenario.add_basic_land(P0, ManaColor::Blue);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Tide", false, "You gain 7 life.")
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    let mut runner = scenario.build();
    let answer = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::OptionalEffectChoice { .. } => {
            Some(GameAction::DecideOptionalEffect { accept: true })
        }
        WaitingFor::EffectZoneChoice { cards, .. } => {
            assert_eq!(cards, &vec![spell]);
            Some(GameAction::SelectCards {
                cards: cards.clone(),
            })
        }
        WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
        WaitingFor::CastOffer { .. } => Some(GameAction::GraveyardPaidCastChoice {
            choice: engine::types::actions::CastChoice::Cast,
        }),
        _ => None,
    };
    runner
        .act(GameAction::ActivateAbility {
            source_id: uvilda,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activates");
    settle(&mut runner, answer);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Exile);
    assert_eq!(counters(&runner, spell, &refine), 3);
    for left in [2, 1] {
        let turn = runner.state().turn_number;
        play_until(
            &mut runner,
            |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > turn,
            answer,
        );
        assert_eq!(counters(&runner, spell, &refine), left);
        assert_eq!(runner.life(P0), 20);
    }
    let turn = runner.state().turn_number;
    play_until(
        &mut runner,
        |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > turn,
        answer,
    );
    assert_eq!(runner.life(P0), 27, "cast for {{U}}");
    assert!(runner.state().objects[&island].tapped);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Qarsi Deceiver
// ---------------------------------------------------------------------------

const QARSI: &str = "{T}: Add {C}. Spend this mana only to cast a face-down creature spell, pay a mana cost to turn a manifested creature face up, or pay a morph cost. (A megamorph cost is a morph cost.)";

/// CR 106.6: a mana não paga mágica comum virada para cima; paga custo de metamorfose e não paga
/// o de disfarce.
#[test]
fn qarsi_deceiver_pays_for_morphs_only() {
    use engine::types::mana::{PaymentContext, SpecialAction};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let qarsi = scenario
        .add_creature_from_oracle(P0, "Qarsi Deceiver", 0, 4, QARSI)
        .id();
    let plain = scenario
        .add_creature_to_hand_from_oracle(P0, "Quiet Bear", 2, 2, "")
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![],
        })
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&plain].card_id;
    assert!(
        runner
            .act(GameAction::CastSpell {
                object_id: plain,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_err(),
        "a face-up creature spell"
    );
    let mut runner = GameRunner::from_state(runner.state().clone());
    runner
        .act(GameAction::ActivateAbility {
            source_id: qarsi,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("mana");
    let unit = runner.state().players[0]
        .mana_pool
        .units()
        .next()
        .expect("one mana");
    let pays = |action| {
        unit.restrictions
            .iter()
            .all(|r| r.allows(&PaymentContext::SpecialAction(action)))
    };
    assert!(!unit.restrictions.is_empty());
    assert!(pays(SpecialAction::TurnMorphOrManifestFaceUp));
    assert!(!pays(SpecialAction::TurnFaceUp), "a disguise cost");
    assert!(!pays(SpecialAction::Foretell));
}

/// A criatura virada para baixo por metamorfose vira por {1} pago com a mana da Qarsi; a de
/// disfarce, não.
#[test]
fn qarsi_deceiver_unmorphs_but_does_not_undisguise() {
    for (text, legal) in [("Morph {1}", true), ("Disguise {1}", false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_creature_from_oracle(P0, "Qarsi Deceiver", 0, 4, QARSI);
        let sleeper = scenario
            .add_creature_to_hand_from_oracle(P0, "Quiet Sleeper", 5, 5, text)
            .with_mana_cost(ManaCost::Cost {
                generic: 5,
                shards: vec![],
            })
            .id();
        let mut runner = scenario.build();
        let mut events = Vec::new();
        engine::game::morph::play_face_down(runner.state_mut(), P0, sleeper, &mut events)
            .expect("face down");
        settle(&mut runner, |_| None);
        assert!(runner.state().objects[&sleeper].face_down);
        let turned = runner.act(GameAction::TurnFaceUp {
            object_id: sleeper,
            x: 0,
        });
        assert_eq!(turned.is_ok(), legal, "{text}");
    }
}

// ---------------------------------------------------------------------------
// Light Up the Night
// ---------------------------------------------------------------------------

const LIGHT_UP: &str = "Light Up the Night deals X damage to any target. It deals X plus 1 damage instead if that target is a creature or planeswalker.\nFlashback—{3}{R}, Remove X loyalty counters from among planeswalkers you control. If you cast this spell this way, X can't be 0. (You may cast this card from your graveyard for its flashback cost. Then exile it.)";

/// Da mão, X vem da mana; uma criatura leva X mais 1.
#[test]
fn light_up_the_night_adds_one_against_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let foe = scenario.add_vanilla(P1, 3, 3);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Light Up the Night", false, LIGHT_UP)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::X, ManaCostShard::Red],
        })
        .id();
    scenario.with_mana_pool(P0, pool(ManaType::Red, 3));
    let mut runner = scenario.build();
    runner.cast(spell).x(2).target_object(foe).resolve();
    assert_eq!(runner.state().objects[&foe].zone, Zone::Graveyard);
}

/// CR 107.3a + CR 702.34a: no recapitular, X é o número de marcadores de lealdade tirados, de um
/// ou mais planeswalkers, e não pode ser 0.
#[test]
fn light_up_the_night_flashback_burns_loyalty() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let walkers = [
        scenario
            .add_planeswalker_from_oracle(P0, "Quiet Mage", "Quiet", 3, "[+1]: You gain 1 life.")
            .id(),
        scenario
            .add_planeswalker_from_oracle(P0, "Loud Mage", "Loud", 2, "[+1]: You gain 1 life.")
            .id(),
    ];
    let spell = scenario
        .add_spell_to_graveyard(P0, "Light Up the Night", false)
        .from_oracle_text(LIGHT_UP)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::X, ManaCostShard::Red],
        })
        .id();
    scenario.with_mana_pool(P0, pool(ManaType::Red, 4));
    let mut runner = scenario.build();
    cast(&mut runner, spell);
    let mut least = None;
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseXValue { min, max, .. } => {
            least = Some(*min);
            assert_eq!(*max, 5);
            Some(GameAction::ChooseX { value: 4 })
        }
        WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: Some(TargetRef::Player(P1)),
        }),
        WaitingFor::PayCost { .. } => Some(GameAction::ChooseRemoveCounterCostDistribution {
            distribution: vec![
                engine::types::game_state::CounterCostChoice {
                    object_id: walkers[0],
                    counter_type: CounterType::Loyalty,
                    count: 3,
                },
                engine::types::game_state::CounterCostChoice {
                    object_id: walkers[1],
                    counter_type: CounterType::Loyalty,
                    count: 1,
                },
            ],
        }),
        WaitingFor::Priority { .. } => None,
        other => panic!("prompt: {other:?}"),
    });
    assert_eq!(least, Some(1), "X can't be 0");
    assert_eq!(runner.life(P1), 16);
    let loyalty: u32 = walkers
        .iter()
        .map(|id| counters(&runner, *id, &CounterType::Loyalty))
        .sum();
    assert_eq!(loyalty, 1);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Exile);
}
