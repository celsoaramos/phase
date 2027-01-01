//! Cobertura de cartas, 31/12/2026: escolhas sobre a própria mão, custos repetidos e janelas de jogo.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::{parse_counter_type, CounterType};
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::{Keyword, ProtectionTarget};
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

// ---------------------------------------------------------------------------
// Worldpurge
// ---------------------------------------------------------------------------

const WORLDPURGE: &str = "Return all permanents to their owners' hands. Each player chooses up to seven cards in their hand, then shuffles the rest into their library. Each player loses all unspent mana.";

/// CR 608.2d: cada jogador guarda até sete cartas da mão, contando as permanentes que
/// voltaram; o resto vai para o grimório.
#[test]
fn worldpurge_keeps_up_to_seven_and_shuffles_the_rest() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let bear = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
    for index in 0..8 {
        scenario.add_card_to_hand(P1, &format!("Held {index}"));
    }
    let held: Vec<ObjectId> = (0..3)
        .map(|index| scenario.add_card_to_hand(P2, &format!("Few {index}")))
        .collect();
    let purge = scenario
        .add_spell_to_hand_from_oracle(P0, "Worldpurge", false, WORLDPURGE)
        .id();
    let mut runner = scenario.build();
    let size = |runner: &GameRunner, player: PlayerId| {
        let player = &runner.state().players[usize::from(player.0)];
        (player.hand.len(), player.library.len())
    };
    cast(&mut runner, purge);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::EffectZoneChoice {
            player,
            cards,
            count,
            min_count,
            ..
        } => {
            // P1 tem nove cartas: devolve ao menos duas. P2 tem três e devolve só uma.
            let away = if *player == P1 {
                assert_eq!((*min_count, *count), (2, 9));
                assert!(cards.contains(&bear), "the returned permanent is in hand");
                vec![cards[0], cards[1]]
            } else {
                assert_eq!((*player, *min_count, *count), (P2, 0, 3));
                vec![held[0]]
            };
            Some(GameAction::SelectCards { cards: away })
        }
        _ => None,
    });
    assert_eq!(size(&runner, P1), (7, 14));
    assert_eq!(size(&runner, P2), (2, 13));
    assert_eq!(size(&runner, P0), (0, 12));
}

// ---------------------------------------------------------------------------
// Urza Assembles the Titans
// ---------------------------------------------------------------------------

const TITANS: &str = "Read ahead (Choose a chapter and start with that many lore counters. Add one after your draw step. Skipped chapters don't trigger. Sacrifice after III.)\nI — Scry 4, then you may reveal the top card of your library. If a planeswalker card is revealed this way, put it into your hand.\nII — You may put a planeswalker card with mana value 6 or less from your hand onto the battlefield.\nIII — You may activate the loyalty abilities of planeswalkers you control twice this turn rather than only once.";

/// CR 606.3 + CR 611.2a: o capítulo III dá duas ativações por planeswalker só neste turno.
#[test]
fn urza_assembles_the_titans_lets_walkers_act_twice() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let saga = scenario
        .add_spell_to_hand(P0, "Urza Assembles the Titans", false)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text_with_keywords(&["Read ahead"], TITANS)
        .id();
    let walker = scenario
        .add_planeswalker_from_oracle(P0, "Quiet Walker", "Quiet", 3, "[+1]: You gain 2 life.")
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, saga);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
            choice: "3".to_string(),
        }),
        _ => None,
    });
    let activate = |runner: &mut GameRunner| {
        runner.act(GameAction::ActivateAbility {
            source_id: walker,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
    };
    for life in [22, 24] {
        activate(&mut runner).expect("activates");
        settle(&mut runner, |_| None);
        assert_eq!(runner.life(P0), life);
    }
    assert!(activate(&mut runner).is_err(), "never a third time");
    let turn = runner.state().turn_number;
    play_until(
        &mut runner,
        |runner| at(P0, Phase::PreCombatMain)(runner) && runner.state().turn_number > turn,
        |_| None,
    );
    activate(&mut runner).expect("activates");
    settle(&mut runner, |_| None);
    assert!(activate(&mut runner).is_err(), "the window closed");
}

// ---------------------------------------------------------------------------
// Thought Dissector
// ---------------------------------------------------------------------------

const DISSECTOR: &str = "{X}, {T}: Target opponent reveals cards from the top of their library until an artifact card or X cards are revealed, whichever comes first. If an artifact card is revealed this way, put it onto the battlefield under your control and sacrifice this artifact. Put the rest of the revealed cards into that player's graveyard.";

fn dissect(x: u32, artifact_at: usize) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let dissector = scenario
        .add_artifact_from_oracle(P0, "Thought Dissector", DISSECTOR)
        .id();
    let mut relic = None;
    for index in (0..6).rev() {
        if index == artifact_at {
            relic = Some(
                scenario
                    .add_spell_to_library_top(P2, "Quiet Relic", false)
                    .as_artifact()
                    .id(),
            );
        } else {
            scenario.add_card_to_library_top(P2, &format!("Quiet Card {index}"));
        }
    }
    scenario.with_mana_pool(P0, colorless(x as usize));
    let mut runner = scenario.build();
    runner
        .activate(dissector, 0)
        .x(x)
        .target_player(P2)
        .resolve();
    runner.advance_until_stack_empty();
    (runner, dissector, relic.expect("the relic"))
}

/// CR 701.20a: para no artefato, que entra sob o seu controle, e aí o artefato é sacrificado.
#[test]
fn thought_dissector_takes_the_artifact_it_finds() {
    let (runner, dissector, relic) = dissect(4, 2);
    assert_eq!(zone(&runner, relic), Zone::Battlefield);
    assert_eq!(runner.state().objects[&relic].controller, P0);
    assert_eq!(zone(&runner, dissector), Zone::Graveyard);
    assert_eq!(runner.state().players[2].graveyard.len(), 2);
    assert_eq!(runner.state().players[2].library.len(), 3);
}

/// CR 107.3a: sem artefato entre as X primeiras, as X vão para o cemitério e nada é sacrificado.
#[test]
fn thought_dissector_stops_after_x_cards() {
    let (runner, dissector, relic) = dissect(2, 2);
    assert_eq!(zone(&runner, relic), Zone::Library);
    assert_eq!(zone(&runner, dissector), Zone::Battlefield);
    assert_eq!(runner.state().players[2].graveyard.len(), 2);
    assert_eq!(runner.state().players[2].library.len(), 4);
}

// ---------------------------------------------------------------------------
// Speedbrood Stalker
// ---------------------------------------------------------------------------

const STALKER: &str = "Flying, Lifelink\nWhen this creature enters, choose target opponent. Secretly choose a creature or planeswalker that player controls. That player sacrifices a creature or planeswalker of their choice, then sacrifices the chosen permanent.";

fn stalk(victim_picks_secret: bool) -> (GameRunner, [ObjectId; 3], ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let bears = ["A", "B", "C"].map(|name| {
        scenario
            .add_creature(P2, &format!("Quiet {name}"), 2, 2)
            .id()
    });
    let bystander = scenario.add_creature(P1, "Quiet Elk", 2, 2).id();
    let stalker = scenario
        .add_creature_to_hand_from_oracle(P0, "Speedbrood Stalker", 3, 4, STALKER)
        .id();
    let mut runner = scenario.build();
    let mut choosers = vec![];
    cast(&mut runner, stalker);
    settle(&mut runner, |runner| {
        let (player, candidates): (PlayerId, Vec<ObjectId>) = match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => {
                return Some(GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P2)),
                })
            }
            WaitingFor::EffectZoneChoice { player, cards, .. } => (*player, cards.clone()),
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => (*player, cards.clone()),
            _ => return None,
        };
        choosers.push(player);
        assert_eq!(candidates.len(), 3, "only that player's creatures");
        let pick = if player == P0 || victim_picks_secret {
            bears[1]
        } else {
            bears[0]
        };
        // CR 608.2d: o oponente não vê a escolha secreta enquanto faz a dele.
        if player == P2 {
            let seen = engine::game::visibility::filter_state_for_viewer(runner.state(), P2);
            let hidden = serde_json::to_string(&seen.resolution_stack).expect("json");
            assert!(!hidden.contains("targets"), "{hidden}");
        }
        Some(GameAction::SelectCards { cards: vec![pick] })
    });
    assert_eq!(choosers, vec![P0, P2]);
    (runner, bears, bystander)
}

#[test]
fn speedbrood_stalker_takes_its_pick_after_theirs() {
    let (runner, bears, bystander) = stalk(false);
    assert_eq!(
        bears.map(|id| zone(&runner, id)),
        [Zone::Graveyard, Zone::Graveyard, Zone::Battlefield]
    );
    assert_eq!(zone(&runner, bystander), Zone::Battlefield);
}

/// Se o oponente já sacrificou a escolhida, ela não custa outra permanente.
#[test]
fn speedbrood_stalker_loses_a_pick_already_sacrificed() {
    let (runner, bears, _) = stalk(true);
    assert_eq!(
        bears.map(|id| zone(&runner, id)),
        [Zone::Battlefield, Zone::Graveyard, Zone::Battlefield]
    );
}

// ---------------------------------------------------------------------------
// Morality Shift, Harness Infinity
// ---------------------------------------------------------------------------

const MORALITY_SHIFT: &str = "Exchange your graveyard and library. Then shuffle your library.";
const HARNESS: &str = "Exchange your hand and graveyard.\nExile Harness Infinity.";

/// CR 701.12f: as duas zonas trocam de lugar de uma vez.
#[test]
fn morality_shift_swaps_graveyard_and_library() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    scenario.with_graveyard(P0, &["Old One", "Old Two"]);
    let shift = scenario
        .add_spell_to_hand_from_oracle(P0, "Morality Shift", false, MORALITY_SHIFT)
        .id();
    let mut runner = scenario.build();
    let old: Vec<ObjectId> = runner.state().players[0]
        .graveyard
        .iter()
        .copied()
        .collect();
    cast(&mut runner, shift);
    settle(&mut runner, |_| None);
    let player = &runner.state().players[0];
    assert_eq!(player.library.len(), 2);
    assert!(old.iter().all(|id| player.library.contains(id)));
    // As doze do grimório, mais a própria mágica.
    assert_eq!(player.graveyard.len(), 13);
    assert_eq!(runner.state().players[1].library.len(), 12);
}

/// CR 701.12f: com o cemitério vazio, a mão inteira vai para lá mesmo assim.
#[test]
fn harness_infinity_exchanges_even_with_an_empty_graveyard() {
    for buried in [vec!["Old One", "Old Two", "Old Three"], vec![]] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_graveyard(P0, &buried);
        scenario.with_cards_in_hand(P0, &["Held One", "Held Two"]);
        let harness = scenario
            .add_spell_to_hand_from_oracle(P0, "Harness Infinity", true, HARNESS)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, harness);
        settle(&mut runner, |_| None);
        let player = &runner.state().players[0];
        assert_eq!(player.hand.len(), buried.len());
        assert_eq!(player.graveyard.len(), 2);
        assert_eq!(zone(&runner, harness), Zone::Exile);
    }
}

// ---------------------------------------------------------------------------
// Monument to Perfection
// ---------------------------------------------------------------------------

const MONUMENT: &str = "{3}, {T}: Search your library for a basic, Sphere, or Locus land card, reveal it, put it into your hand, then shuffle.\n{3}: This artifact becomes a 9/9 Phyrexian Construct artifact creature, loses all abilities, and gains indestructible and toxic 9. Activate only if there are nine or more lands with different names among the basic, Sphere, and Locus lands you control.";

fn monument(names: &[&str]) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let monument = scenario
        .add_artifact_from_oracle(P0, "Monument to Perfection", MONUMENT)
        .id();
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Green,
    ] {
        scenario.add_basic_land(P0, color);
    }
    for name in names {
        scenario.add_land(P0, name).with_subtypes(vec!["Sphere"]);
    }
    scenario.add_land(P0, "Quiet Meadow");
    scenario.with_mana_pool(P0, colorless(3));
    (scenario.build(), monument)
}

/// CR 201.2: contam os nomes diferentes entre os terrenos básicos, Esfera e Locus.
#[test]
fn monument_to_perfection_needs_nine_names() {
    let transform = |runner: &mut GameRunner, monument: ObjectId| {
        runner.act(GameAction::ActivateAbility {
            source_id: monument,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        })
    };
    let (mut runner, id) = monument(&["Orb A", "Orb B", "Orb C"]);
    assert!(transform(&mut runner, id).is_err(), "eight names");
    let (mut runner, id) = monument(&["Orb A", "Orb B", "Orb C", "Orb D"]);
    transform(&mut runner, id).expect("nine names");
    settle(&mut runner, |_| None);
    let object = &runner.state().objects[&id];
    assert_eq!((object.power, object.toughness), (Some(9), Some(9)));
    assert!(object.has_keyword(&Keyword::Indestructible));
    assert!(object.has_keyword(&Keyword::Toxic(9)));
    assert!(object.abilities.is_empty(), "it lost its abilities");
    for subtype in ["Phyrexian", "Construct"] {
        assert!(object.card_types.subtypes.iter().any(|own| own == subtype));
    }
}

/// CR 701.23a: a busca acha um terreno básico, Esfera ou Locus, e nenhum outro.
#[test]
fn monument_to_perfection_finds_the_three_kinds_of_land() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let monument = scenario
        .add_artifact_from_oracle(P0, "Monument to Perfection", MONUMENT)
        .id();
    let meadow = scenario.add_land_to_library_top(P0, "Quiet Meadow").id();
    let mut wanted = vec![];
    for (name, subtype) in [("Quiet Orb", "Sphere"), ("Quiet Post", "Locus")] {
        wanted.push(
            scenario
                .add_land_to_library_top(P0, name)
                .with_subtypes(vec![subtype])
                .id(),
        );
    }
    scenario.with_mana_pool(P0, colorless(3));
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: monument,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activates");
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::SearchChoice { cards, .. } => {
            assert!(!cards.contains(&meadow));
            assert!(wanted.iter().all(|id| cards.contains(id)));
            Some(GameAction::SelectCards {
                cards: vec![wanted[1]],
            })
        }
        _ => None,
    });
    assert_eq!(zone(&runner, wanted[1]), Zone::Hand);
}

// ---------------------------------------------------------------------------
// Minamo's Meddling
// ---------------------------------------------------------------------------

const MEDDLING: &str = "Counter target spell. That spell's controller reveals their hand, then discards each card with the same name as a card spliced onto that spell.";

/// CR 702.47c: só descarta o que tem o nome de uma carta que foi unida à mágica anulada.
#[test]
fn minamos_meddling_discards_the_spliced_names() {
    for splice in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let host = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Rite", true, "You gain 3 life.")
            .with_subtypes(vec!["Arcane"])
            .id();
        let mut quiet = vec![];
        for _ in 0..2 {
            quiet.push(
                scenario
                    .add_spell_to_hand(P0, "Quiet Pact", true)
                    .from_oracle_text_with_keywords(
                        &["Splice"],
                        "You gain 1 life.\nSplice onto Arcane {1}",
                    )
                    .id(),
            );
        }
        let other = scenario.add_card_to_hand(P0, "Quiet Card");
        let meddling = scenario
            .add_spell_to_hand_from_oracle(P1, "Minamo's Meddling", true, MEDDLING)
            .id();
        scenario.with_mana_pool(P0, colorless(2));
        let mut runner = scenario.build();
        cast(&mut runner, host);
        while let WaitingFor::SpliceOffer { eligible, .. } = &runner.state().waiting_for {
            let card = (splice && eligible.len() == 2).then(|| eligible[0]);
            runner
                .act(GameAction::RespondToSpliceOffer { card })
                .expect("answers");
        }
        runner.act(GameAction::PassPriority).expect("P1 responds");
        cast(&mut runner, meddling);
        if matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ) {
            runner.choose_first_legal_target().expect("the spell");
        }
        settle(&mut runner, |_| None);
        assert_eq!(runner.life(P0), 20, "countered");
        let expected = if splice { Zone::Graveyard } else { Zone::Hand };
        assert!(quiet.iter().all(|id| zone(&runner, *id) == expected));
        assert_eq!(zone(&runner, other), Zone::Hand);
    }
}

// ---------------------------------------------------------------------------
// Kotose, the Silent Spider
// ---------------------------------------------------------------------------

const KOTOSE: &str = "When Kotose enters, exile target card other than a basic land card from an opponent's graveyard. Search that player's graveyard, hand, and library for any number of cards with the same name as that card and exile them. Then that player shuffles. For as long as you control Kotose, you may play one of the exiled cards, and you may spend mana as though it were mana of any color to cast it.";

/// CR 607.2: exila a carta e as cópias dela em três zonas do dono, e dá para jogar uma delas,
/// com mana de qualquer cor, enquanto você controlar Kotose.
#[test]
fn kotose_steals_every_copy_and_plays_one() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let cost = || mana(0, vec![ManaCostShard::Green]);
    let mut copies = vec![scenario
        .add_spell_to_graveyard(P2, "Quiet Bolt", true)
        .from_oracle_text("You gain 5 life.")
        .with_mana_cost(cost())
        .id()];
    copies.push(
        scenario
            .add_spell_to_hand_from_oracle(P2, "Quiet Bolt", true, "You gain 5 life.")
            .with_mana_cost(cost())
            .id(),
    );
    copies.push(
        scenario
            .add_spell_to_library_top(P2, "Quiet Bolt", true)
            .from_oracle_text("You gain 5 life.")
            .with_mana_cost(cost())
            .id(),
    );
    let theirs = scenario
        .add_spell_to_hand_from_oracle(P1, "Quiet Bolt", true, "You gain 5 life.")
        .id();
    let kotose = scenario
        .add_creature_to_hand_from_oracle(P0, "Kotose, the Silent Spider", 4, 4, KOTOSE)
        .id();
    scenario.add_basic_land(P0, ManaColor::Blue);
    scenario.add_basic_land(P0, ManaColor::Blue);
    let mut runner = scenario.build();
    cast(&mut runner, kotose);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TriggerTargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(copies[0])),
        }),
        WaitingFor::SearchChoice { cards, .. } => {
            let found: Vec<ObjectId> = copies[1..].to_vec();
            assert!(found.iter().all(|id| cards.contains(id)));
            assert!(!cards.contains(&theirs));
            Some(GameAction::SelectCards { cards: found })
        }
        _ => None,
    });
    assert!(copies.iter().all(|id| zone(&runner, *id) == Zone::Exile));
    assert_eq!(zone(&runner, theirs), Zone::Hand);
    cast(&mut runner, copies[1]);
    settle(&mut runner, |_| None);
    assert_eq!(runner.life(P0), 25);
    let card_id = runner.state().objects[&copies[0]].card_id;
    assert!(
        runner
            .act(GameAction::CastSpell {
                object_id: copies[0],
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_err(),
        "only one of them"
    );
}

// ---------------------------------------------------------------------------
// Primitive Justice
// ---------------------------------------------------------------------------

const JUSTICE: &str = "As an additional cost to cast this spell, you may pay {1}{R} and/or {1}{G} any number of times.\nDestroy target artifact. For each additional {1}{R} you paid, destroy another target artifact. For each additional {1}{G} you paid, destroy another target artifact, and you gain 1 life.";

/// CR 601.2b: cada custo adicional é contado à parte; só os de {1}{G} dão vida.
#[test]
fn primitive_justice_counts_each_cost_apart() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let relics: Vec<ObjectId> = (0..5)
        .map(|index| {
            scenario
                .add_artifact_from_oracle(P1, &format!("Quiet Relic {index}"), "")
                .id()
        })
        .collect();
    let justice = scenario
        .add_spell_to_hand_from_oracle(P0, "Primitive Justice", false, JUSTICE)
        .id();
    let mut mana = pool(ManaType::Red, 1);
    mana.extend(pool(ManaType::Green, 2));
    mana.extend(colorless(3));
    scenario.with_mana_pool(P0, mana);
    let mut runner = scenario.build();
    cast(&mut runner, justice);
    let mut answers = vec![true, true, true];
    let mut targets = relics[..4].iter();
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::OptionalCostChoice { .. } => Some(GameAction::DecideOptionalCost {
            index: usize::from(!answers.pop().expect("no further offer")),
        }),
        WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(*targets.next().expect("four targets"))),
        }),
        WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
        _ => None,
    });
    assert!(relics[..4]
        .iter()
        .all(|id| zone(&runner, *id) == Zone::Graveyard));
    assert_eq!(zone(&runner, relics[4]), Zone::Battlefield);
    assert_eq!(runner.life(P0), 22, "one life for each {{1}}{{G}}");
}

// ---------------------------------------------------------------------------
// Descent into Madness
// ---------------------------------------------------------------------------

const DESCENT: &str = "At the beginning of your upkeep, put a despair counter on this enchantment, then each player exiles X permanents they control and/or cards from their hand, where X is the number of despair counters on this enchantment.";

/// CR 608.2d: cada jogador reparte os X como quiser entre a mesa e a mão; quem tem menos exila tudo.
#[test]
fn descent_into_madness_eats_hands_and_boards() {
    let despair = parse_counter_type("despair");
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let descent = scenario
        .add_enchantment_from_oracle(P0, "Descent into Madness", DESCENT)
        .id();
    scenario.with_counter(descent, despair.clone(), 1);
    let own = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let own_card = scenario.add_card_to_hand(P0, "Quiet Card");
    let theirs: Vec<ObjectId> = (0..3)
        .map(|index| {
            scenario
                .add_creature(P1, &format!("Quiet Elk {index}"), 2, 2)
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    // P2 fica sem mão e sem mesa até a manutenção de P0.
    let mut asked = vec![];
    play_until(&mut runner, at(P0, Phase::Draw), |runner| {
        match &runner.state().waiting_for {
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                count,
                ..
            } => {
                asked.push((*player, *count));
                let picks = if *player == P0 {
                    assert!(cards.contains(&own) && cards.contains(&own_card));
                    vec![own, own_card]
                } else {
                    cards.iter().copied().take(*count).collect()
                };
                Some(GameAction::SelectCards { cards: picks })
            }
            _ => None,
        }
    });
    assert_eq!(counters(&runner, descent, &despair), 2);
    assert_eq!(asked[0], (P0, 2));
    assert_eq!(asked[1], (P1, 2));
    assert_eq!(zone(&runner, own), Zone::Exile);
    assert_eq!(zone(&runner, own_card), Zone::Exile);
    assert_eq!(zone(&runner, descent), Zone::Battlefield);
    let gone = theirs
        .iter()
        .filter(|id| zone(&runner, **id) == Zone::Exile)
        .count();
    assert!(gone <= 2);
}

// ---------------------------------------------------------------------------
// Scaleguard Sentinels
// ---------------------------------------------------------------------------

const SENTINELS: &str = "As an additional cost to cast this spell, you may reveal a Dragon card from your hand.\nThis creature enters with a +1/+1 counter on it if you revealed a Dragon card or controlled a Dragon as you cast this spell.";

/// CR 601.2 + CR 614.12: vale revelar um Dragão ou já controlar um ao conjurar, não ao entrar.
#[test]
fn scaleguard_sentinels_remember_the_dragon() {
    // (dragão na mão revelado, dragão na mesa ao conjurar) → marcadores
    for (reveal, control, expected) in [(true, false, 1), (false, true, 1), (false, false, 0)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let held = scenario
            .add_creature_to_hand(P0, "Quiet Drake", 4, 4)
            .with_subtypes(vec!["Dragon"])
            .id();
        let dragon = control.then(|| {
            scenario
                .add_creature(P0, "Quiet Wyrm", 4, 4)
                .with_subtypes(vec!["Dragon"])
                .id()
        });
        let sentinels = scenario
            .add_creature_to_hand_from_oracle(P0, "Scaleguard Sentinels", 2, 3, SENTINELS)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, sentinels);
        while !matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            let action = match &runner.state().waiting_for {
                WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost {
                    index: usize::from(!reveal),
                },
                WaitingFor::PayCost { choices, .. } => {
                    assert_eq!(choices, &vec![held]);
                    GameAction::SelectCards { cards: vec![held] }
                }
                other => panic!("unexpected prompt: {other:?}"),
            };
            runner.act(action).expect("answers");
        }
        // O Dragão sai da mesa em resposta; a resposta foi dada ao conjurar.
        if let Some(dragon) = dragon {
            let mut events = vec![];
            engine::game::zones::move_to_zone(
                runner.state_mut(),
                dragon,
                Zone::Graveyard,
                &mut events,
            );
        }
        settle(&mut runner, |_| None);
        assert_eq!(zone(&runner, sentinels), Zone::Battlefield);
        assert_eq!(
            counters(&runner, sentinels, &CounterType::Plus1Plus1),
            expected,
            "reveal {reveal}, control {control}"
        );
    }
}

// ---------------------------------------------------------------------------
// Mavinda, Students' Advocate
// ---------------------------------------------------------------------------

const MAVINDA: &str = "Flying\n{0}: You may cast target instant or sorcery card from your graveyard this turn. If that spell doesn't target a creature you control, it costs {8} more to cast this way. If that spell would be put into your graveyard, exile it instead. Activate only once each turn. (You still pay the spell's costs. Timing rules for the spell still apply.)";

/// CR 601.2f: {8} a mais só se a mágica não tiver uma criatura sua como alvo; e ela é exilada.
#[test]
fn mavinda_taxes_spells_that_spare_your_creatures() {
    for (mine, pool_size, castable) in [(true, 1, true), (false, 8, false), (false, 9, true)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let mavinda = scenario
            .add_creature_from_oracle(P0, "Mavinda, Students' Advocate", 2, 3, MAVINDA)
            .id();
        let other = scenario.add_creature(P1, "Quiet Elk", 2, 2).id();
        let trick = scenario
            .add_spell_to_graveyard(P0, "Quiet Trick", true)
            .from_oracle_text("Target creature gets +1/+1 until end of turn.")
            .with_mana_cost(mana(1, vec![]))
            .id();
        scenario.with_mana_pool(P0, colorless(pool_size));
        let mut runner = scenario.build();
        runner
            .act(GameAction::ActivateAbility {
                source_id: mavinda,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("activates");
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(trick)),
            }),
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        });
        let target = if mine { mavinda } else { other };
        cast(&mut runner, trick);
        let aimed = runner.act(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(target)),
        });
        assert_eq!(aimed.is_ok(), castable, "mine {mine}, {pool_size} mana");
        if castable {
            settle(&mut runner, |_| None);
            assert_eq!(runner.state().objects[&target].power, Some(3));
            assert_eq!(zone(&runner, trick), Zone::Exile);
            assert_eq!(runner.state().players[0].mana_pool.total(), 0);
        }
    }
}

// ---------------------------------------------------------------------------
// Judgment of Alexander
// ---------------------------------------------------------------------------

const JUDGMENT: &str = "Prevent all damage that would be dealt to you this turn by sources your opponents control. Whenever damage from a creature is prevented this way, each commander creature you control deals damage equal to its power to that creature.";

/// CR 615.5: cada comandante seu devolve dano a cada criatura que teve o dano prevenido.
#[test]
fn judgment_of_alexander_strikes_back_with_commanders() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let commander = scenario.add_creature(P0, "Quiet Captain", 3, 3).id();
    scenario.add_creature(P0, "Quiet Bear", 2, 2);
    let attackers = [
        scenario.add_creature(P1, "Quiet Elk", 2, 3).id(),
        scenario.add_creature(P1, "Quiet Wall", 1, 4).id(),
    ];
    let judgment = scenario
        .add_spell_to_hand_from_oracle(P0, "Judgment of Alexander", true, JUDGMENT)
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&commander)
        .expect("the commander")
        .is_commander = true;
    let mut swung = false;
    play_until(
        &mut runner,
        |runner| {
            matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0)
                && runner.state().phase == Phase::DeclareAttackers
        },
        |runner| match &runner.state().waiting_for {
            WaitingFor::DeclareAttackers { .. } if runner.state().active_player == P1 && !swung => {
                swung = true;
                Some(GameAction::DeclareAttackers {
                    attacks: attackers
                        .iter()
                        .map(|id| (*id, AttackTarget::Player(P0)))
                        .collect(),
                    bands: vec![],
                })
            }
            _ => None,
        },
    );
    cast(&mut runner, judgment);
    play_until(&mut runner, at(P1, Phase::PostCombatMain), |_| None);
    assert_eq!(runner.life(P0), 20);
    assert_eq!(zone(&runner, attackers[0]), Zone::Graveyard);
    assert_eq!(zone(&runner, attackers[1]), Zone::Battlefield);
    assert_eq!(runner.state().objects[&attackers[1]].damage_marked, 3);
}

// ---------------------------------------------------------------------------
// Grifter's Blade
// ---------------------------------------------------------------------------

const BLADE: &str = "Flash\nAs this Equipment enters, choose a creature you control it could be attached to. If you do, it enters attached to that creature.\nEquipped creature gets +1/+1.\nEquip {1}";

/// CR 301.5b + CR 614.12a: entra já presa à criatura escolhida, só entre as que ela pode equipar.
#[test]
fn grifters_blade_enters_attached() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let elk = scenario.add_creature(P0, "Quiet Elk", 3, 3).id();
    let guarded = scenario
        .add_creature(P0, "Quiet Monk", 1, 1)
        .with_keyword(Keyword::Protection(ProtectionTarget::CardType(
            "artifacts".to_string(),
        )))
        .id();
    let theirs = scenario.add_creature(P1, "Quiet Foe", 2, 2).id();
    let blade = scenario
        .add_artifact_to_hand_from_oracle(P0, "Grifter's Blade", BLADE)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, blade);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseObjectsSelection { eligible, .. } => {
            assert!(eligible.contains(&TargetRef::Object(bear)));
            assert!(!eligible.contains(&TargetRef::Object(guarded)));
            assert!(!eligible.contains(&TargetRef::Object(theirs)));
            Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(elk)],
            })
        }
        _ => None,
    });
    assert_eq!(zone(&runner, blade), Zone::Battlefield);
    assert_eq!(runner.state().objects[&elk].power, Some(4));
    assert_eq!(runner.state().objects[&bear].power, Some(2));
}

/// Sem criatura, entra solta.
#[test]
fn grifters_blade_enters_alone_without_a_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let blade = scenario
        .add_artifact_to_hand_from_oracle(P0, "Grifter's Blade", BLADE)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, blade);
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, blade), Zone::Battlefield);
    assert!(runner.state().objects[&blade].attached_to.is_none());
}

// ---------------------------------------------------------------------------
// Brazen Cannonade
// ---------------------------------------------------------------------------

const CANNONADE: &str = "Whenever an attacking creature you control dies, this enchantment deals 2 damage to each opponent.\nRaid — At the beginning of each of your postcombat main phases, if you attacked this turn, exile the top card of your library. Until end of combat on your next turn, you may play that card.";

/// CR 511.2: a carta exilada dá para jogar até o fim do combate do seu próximo turno.
#[test]
fn brazen_cannonade_lends_the_card_until_the_next_combat_ends() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P1]);
    for index in 0..8 {
        scenario
            .add_spell_to_library_top(P0, &format!("Quiet Charm {index}"), true)
            .from_oracle_text("You gain 1 life.");
    }
    scenario.add_enchantment_from_oracle(P0, "Brazen Cannonade", CANNONADE);
    let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let mut runner = scenario.build();
    let mut attacked = false;
    play_until(
        &mut runner,
        at(P0, Phase::PostCombatMain),
        |runner| match &runner.state().waiting_for {
            WaitingFor::DeclareAttackers { .. } if !attacked => {
                attacked = true;
                Some(GameAction::DeclareAttackers {
                    attacks: vec![(bear, AttackTarget::Player(P1))],
                    bands: vec![],
                })
            }
            _ => None,
        },
    );
    let exiled = |runner: &GameRunner| -> Vec<ObjectId> {
        runner
            .state()
            .exile
            .iter()
            .copied()
            .filter(|id| !runner.state().objects[id].casting_permissions.is_empty())
            .collect()
    };
    let lent = exiled(&runner);
    assert_eq!(lent.len(), 1, "raid exiled one card");
    let turn = runner.state().turn_number;
    let discard = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::DiscardToHandSize { count, .. } => Some(GameAction::SelectCards {
            cards: runner.state().players[0]
                .hand
                .iter()
                .copied()
                .take(*count)
                .collect(),
        }),
        _ => None,
    };
    play_until(
        &mut runner,
        |runner| at(P0, Phase::PreCombatMain)(runner) && runner.state().turn_number > turn,
        discard,
    );
    assert_eq!(exiled(&runner), lent, "still lent on the next turn");
    let mut late = GameRunner::from_state(runner.state().clone());
    cast(&mut runner, lent[0]);
    settle(&mut runner, |_| None);
    assert_eq!(runner.life(P0), 21);
    // Sem atacar, a permissão acaba junto com o combate.
    play_until(&mut late, at(P0, Phase::PostCombatMain), |_| None);
    assert!(exiled(&late).is_empty());
}

// ---------------------------------------------------------------------------
// Atacar pagando com permanentes: Leviathan, Exalted Dragon, Floodtide Serpent
// ---------------------------------------------------------------------------

/// Chega à declaração de atacantes de P0, com `answer` para os outros pedidos.
fn to_attack(runner: &mut GameRunner, answer: impl FnMut(&GameRunner) -> Option<GameAction>) {
    play_until(
        runner,
        |runner| {
            matches!(
                runner.state().waiting_for,
                WaitingFor::DeclareAttackers { player: P0, .. }
            )
        },
        answer,
    );
}

fn swing(runner: &mut GameRunner, attackers: &[ObjectId]) {
    runner
        .act(GameAction::DeclareAttackers {
            attacks: attackers
                .iter()
                .map(|id| (*id, AttackTarget::Player(P1)))
                .collect(),
            bands: vec![],
        })
        .expect("declares");
}

fn attacking(runner: &GameRunner) -> Vec<ObjectId> {
    runner
        .state()
        .combat
        .as_ref()
        .map(|combat| {
            combat
                .attackers
                .iter()
                .map(|attacker| attacker.object_id)
                .collect()
        })
        .unwrap_or_default()
}

const LEVIATHAN: &str = "Trample\nThis creature enters tapped and doesn't untap during your untap step.\nAt the beginning of your upkeep, you may sacrifice two Islands. If you do, untap this creature.\nThis creature can't attack unless you sacrifice two Islands. (This cost is paid as attackers are declared.)";

/// CR 508.1h + CR 508.1k: duas Ilhas para desvirar e mais duas para atacar.
#[test]
fn leviathan_eats_islands_to_untap_and_to_attack() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let islands: Vec<ObjectId> = (0..5)
        .map(|_| scenario.add_basic_land(P0, ManaColor::Blue))
        .collect();
    let forest = scenario.add_basic_land(P0, ManaColor::Green);
    let leviathan = scenario
        .add_creature_to_hand_from_oracle(P0, "Leviathan", 10, 10, LEVIATHAN)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, leviathan);
    settle(&mut runner, |_| None);
    assert!(runner.state().objects[&leviathan].tapped, "enters tapped");
    let turn = runner.state().turn_number;
    let feed = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::OptionalEffectChoice { .. } => {
            Some(GameAction::DecideOptionalEffect { accept: true })
        }
        WaitingFor::EffectZoneChoice { cards, .. } => {
            assert!(!cards.contains(&forest));
            Some(GameAction::SelectCards {
                cards: islands[..2].to_vec(),
            })
        }
        WaitingFor::DeclareAttackers { .. } => Some(GameAction::DeclareAttackers {
            attacks: vec![],
            bands: vec![],
        }),
        _ => None,
    };
    play_until(
        &mut runner,
        |runner| {
            runner.state().turn_number > turn + 1
                && matches!(
                    runner.state().waiting_for,
                    WaitingFor::DeclareAttackers { player: P0, .. }
                )
        },
        feed,
    );
    assert!(!runner.state().objects[&leviathan].tapped, "untapped");
    swing(&mut runner, &[leviathan]);
    let WaitingFor::PayCost { choices, count, .. } = &runner.state().waiting_for else {
        panic!("pays to attack: {:?}", runner.state().waiting_for);
    };
    assert_eq!((choices.as_slice(), *count), (&islands[2..], 2));
    runner
        .act(GameAction::SelectCards {
            cards: islands[2..4].to_vec(),
        })
        .expect("pays");
    assert_eq!(attacking(&runner), vec![leviathan]);
    assert_eq!(
        islands
            .iter()
            .filter(|id| zone(&runner, **id) == Zone::Battlefield)
            .count(),
        1
    );
    assert_eq!(zone(&runner, forest), Zone::Battlefield);
}

const EXALTED: &str = "Flying\nThis creature can't attack unless you sacrifice a land. (This cost is paid as attackers are declared.)";

/// Dois Dragões pagam dois terrenos; com um terreno só, os dois não podem atacar juntos.
#[test]
fn exalted_dragons_each_cost_a_land() {
    for lands in [1, 2] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let dragons = ["A", "B"].map(|name| {
            scenario
                .add_creature_from_oracle(P0, &format!("Exalted Dragon {name}"), 5, 5, EXALTED)
                .id()
        });
        let lands: Vec<ObjectId> = (0..lands)
            .map(|_| scenario.add_basic_land(P0, ManaColor::White))
            .collect();
        let mut runner = scenario.build();
        to_attack(&mut runner, |_| None);
        if lands.len() == 1 {
            let both = runner.act(GameAction::DeclareAttackers {
                attacks: dragons
                    .iter()
                    .map(|id| (*id, AttackTarget::Player(P1)))
                    .collect(),
                bands: vec![],
            });
            assert!(both.is_err(), "one land pays for one Dragon");
            swing(&mut runner, &dragons[..1]);
        } else {
            swing(&mut runner, &dragons);
        }
        while let WaitingFor::PayCost { choices, count, .. } = &runner.state().waiting_for {
            let cards = choices[..*count].to_vec();
            runner.act(GameAction::SelectCards { cards }).expect("pays");
        }
        assert_eq!(attacking(&runner).len(), lands.len());
        assert!(lands.iter().all(|id| zone(&runner, *id) == Zone::Graveyard));
    }
}

const FLOODTIDE: &str = "This creature can't attack unless you return an enchantment you control to its owner's hand. (This cost is paid as attackers are declared.)";

#[test]
fn floodtide_serpent_returns_an_enchantment_to_attack() {
    for enchanted in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let serpent = scenario
            .add_creature_from_oracle(P0, "Floodtide Serpent", 4, 4, FLOODTIDE)
            .id();
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let shrine = enchanted.then(|| {
            scenario
                .add_enchantment_from_oracle(P0, "Quiet Shrine", "")
                .id()
        });
        let mut runner = scenario.build();
        to_attack(&mut runner, |_| None);
        let WaitingFor::DeclareAttackers {
            valid_attacker_ids, ..
        } = &runner.state().waiting_for
        else {
            unreachable!()
        };
        assert_eq!(valid_attacker_ids.contains(&serpent), enchanted);
        assert!(valid_attacker_ids.contains(&bear));
        let Some(shrine) = shrine else { continue };
        swing(&mut runner, &[serpent]);
        if matches!(runner.state().waiting_for, WaitingFor::PayCost { .. }) {
            runner
                .act(GameAction::SelectCards {
                    cards: vec![shrine],
                })
                .expect("pays");
        }
        assert_eq!(attacking(&runner), vec![serpent]);
        assert_eq!(zone(&runner, shrine), Zone::Hand);
    }
}

// ---------------------------------------------------------------------------
// Samite Ministration
// ---------------------------------------------------------------------------

const MINISTRATION: &str = "Prevent all damage that would be dealt to you this turn by a source of your choice. Whenever damage from a black or red source is prevented this way this turn, you gain that much life.";

/// CR 615.5: só o dano prevenido de uma fonte preta ou vermelha dá vida.
#[test]
fn samite_ministration_gains_life_from_black_and_red_sources() {
    for (color, life) in [
        (ManaColor::Red, 23),
        (ManaColor::Black, 23),
        (ManaColor::Green, 20),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let raider = scenario
            .add_creature(P1, "Quiet Raider", 3, 3)
            .with_color(vec![color])
            .id();
        let ministration = scenario
            .add_spell_to_hand_from_oracle(P0, "Samite Ministration", true, MINISTRATION)
            .id();
        let mut runner = scenario.build();
        let mut swung = false;
        play_until(
            &mut runner,
            |runner| {
                matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0)
                    && runner.state().phase == Phase::DeclareAttackers
            },
            |runner| match &runner.state().waiting_for {
                WaitingFor::DeclareAttackers { .. }
                    if runner.state().active_player == P1 && !swung =>
                {
                    swung = true;
                    Some(GameAction::DeclareAttackers {
                        attacks: vec![(raider, AttackTarget::Player(P0))],
                        bands: vec![],
                    })
                }
                _ => None,
            },
        );
        cast(&mut runner, ministration);
        play_until(
            &mut runner,
            at(P1, Phase::PostCombatMain),
            |runner| match &runner.state().waiting_for {
                WaitingFor::DamageSourceChoice { .. } => {
                    Some(GameAction::ChooseDamageSource { source: raider })
                }
                _ => None,
            },
        );
        assert_eq!(runner.life(P0), life, "{color:?}");
    }
}
