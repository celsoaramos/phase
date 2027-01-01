//! Cobertura de cartas, 01/01/2027: moer em laço, "a primeira vez no turno", escolhas lidas pela
//! frase seguinte, cópias e trocas.

use engine::game::combat::AttackTarget;
use engine::game::deck_loading::DeckEntry;
use engine::game::game_object::BackFaceData;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::{CastChoice, GameAction};
use engine::types::card::CardFace;
use engine::types::card_type::{CardType, CoreType};
use engine::types::counter::CounterType;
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

fn other_face(name: &str, core_types: Vec<CoreType>) -> BackFaceData {
    BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: name.to_string(),
        power: Some(4),
        toughness: Some(4),
        loyalty: None,
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![],
            core_types,
            subtypes: vec![],
        },
        mana_cost: ManaCost::default(),
        keywords: vec![],
        abilities: vec![],
        trigger_definitions: Default::default(),
        replacement_definitions: Default::default(),
        static_definitions: Default::default(),
        color: vec![],
        printed_ref: None,
        modal: None,
        additional_cost: None,
        strive_cost: None,
        casting_restrictions: vec![],
        casting_options: vec![],
        layout_kind: None,
        parse_warnings: vec![],
    }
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
// Helm of Obedience
// ---------------------------------------------------------------------------

const HELM: &str = "{X}, {T}: Target opponent mills a card, then repeats this process until a creature card or X cards have been put into their graveyard this way, whichever comes first. If one or more creature cards were put into that graveyard this way, sacrifice this artifact and put one of them onto the battlefield under your control. X can't be 0.";
const REST: &str = "If a card would be put into a graveyard from anywhere, exile it instead.";

/// CR 608.2c + CR 614.6: mói uma carta de cada vez e para na criatura ou em X; com as cartas indo
/// para o exílio nada foi posto no cemitério, e o laço só para com o fim do grimório.
#[test]
fn helm_of_obedience_mills_until_a_creature_or_x_cards() {
    for (x, rest) in [(4, false), (2, false), (1, true)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P1]);
        let beast = scenario
            .add_creature_to_library_top(P1, "Quiet Beast", 5, 5)
            .id();
        scenario.add_card_to_library_top(P1, "Quiet Second");
        scenario.add_card_to_library_top(P1, "Quiet First");
        let helm = scenario
            .add_artifact_from_oracle(P0, "Helm of Obedience", HELM)
            .id();
        if rest {
            scenario.add_enchantment_from_oracle(P0, "Quiet Rest", REST);
        }
        scenario.with_mana_pool(P0, colorless(x as usize));
        let mut runner = scenario.build();
        assert!(activate(&mut runner, helm, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseXValue { min, .. } => {
                assert_eq!(*min, 1);
                Some(GameAction::ChooseX { value: x })
            }
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Player(P1)),
            _ => None,
        });
        let state = runner.state();
        let left = state.players[1].library.len();
        let object = &state.objects[&beast];
        match (x, rest) {
            (4, _) => {
                assert_eq!((left, state.players[1].graveyard.len()), (12, 2));
                assert_eq!((object.zone, object.controller), (Zone::Battlefield, P0));
                assert_eq!(zone(&runner, helm), Zone::Graveyard);
            }
            (_, false) => {
                assert_eq!((left, state.players[1].graveyard.len()), (13, 2));
                assert_eq!(object.zone, Zone::Library);
                assert_eq!(zone(&runner, helm), Zone::Battlefield);
            }
            (_, true) => {
                assert_eq!((left, state.exile.len()), (0, 15));
                assert_eq!(zone(&runner, helm), Zone::Battlefield);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The Tale of Tamiyo
// ---------------------------------------------------------------------------

const TALE: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI, II, III — Mill two cards. If two cards that share a card type were milled this way, draw a card and repeat this process.\nIV — Exile any number of target instant, sorcery, and/or Tamiyo planeswalker cards from your graveyard. Copy them. You may cast any number of the copies.";

fn tale(scenario: &mut GameScenario, lore: u32) {
    let saga = scenario
        .add_enchantment_from_oracle(P0, "The Tale of Tamiyo", "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(TALE)
        .id();
    scenario.with_counter(saga, CounterType::Lore, lore);
}

/// CR 714.3c: o próximo marcador de conhecimento entra no início da fase principal do dono.
fn to_the_next_chapter(runner: &mut GameRunner) {
    play_until(
        runner,
        |runner| {
            runner.state().turn_number > 2
                && runner.state().active_player == P0
                && runner.state().phase == Phase::PreCombatMain
                && !runner.state().stack.is_empty()
        },
        |_| None,
    );
}

#[test]
fn the_tale_of_tamiyo_mills_again_while_the_pair_matches() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    for name in ["Quiet Cat", "Quiet Fox"] {
        scenario.add_creature_to_library_top(P0, name, 1, 1);
    }
    // De cima para baixo: a compra do turno, duas criaturas, a compra da carta, terreno e criatura.
    scenario.add_land_to_library_top(P0, "Quiet Field");
    scenario.add_card_to_library_top(P0, "Quiet Draw");
    for name in ["Quiet Elk", "Quiet Ox"] {
        scenario.add_creature_to_library_top(P0, name, 1, 1);
    }
    scenario.add_card_to_library_top(P0, "Quiet Turn Draw");
    tale(&mut scenario, 0);
    let mut runner = scenario.build();
    to_the_next_chapter(&mut runner);
    settle(&mut runner, |_| None);
    assert_eq!(
        names(&runner, P0, Zone::Graveyard),
        ["Quiet Elk", "Quiet Field", "Quiet Fox", "Quiet Ox"]
    );
    assert_eq!(
        names(&runner, P0, Zone::Hand),
        ["Quiet Draw", "Quiet Turn Draw"]
    );
}

/// CR 707.12 + CR 707.12a: uma cópia de cada carta exilada, conjurada pagando o custo dela; a que
/// não se conjura deixa de existir, e as cartas ficam no exílio.
#[test]
fn the_tale_of_tamiyo_casts_the_copies_for_their_costs() {
    for casts in [2, 1, 0] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let mut shelf = vec![];
        for (name, cost, life) in [("Quiet Verse", 1, 3), ("Quiet Lesson", 2, 5)] {
            shelf.push(
                scenario
                    .add_spell_to_graveyard(P0, name, false)
                    .from_oracle_text(&format!("You gain {life} life."))
                    .with_mana_cost(mana(cost, vec![]))
                    .id(),
            );
        }
        let cat = scenario
            .add_creature_to_graveyard(P0, "Quiet Cat", 1, 1)
            .id();
        tale(&mut scenario, 3);
        let mut runner = scenario.build();
        play_until(
            &mut runner,
            |runner| {
                runner.state().turn_number > 2
                    && matches!(
                        runner.state().waiting_for,
                        WaitingFor::TriggerTargetSelection { .. }
                    )
            },
            |_| None,
        );
        let mut picks = shelf.iter();
        let mut offers = 0;
        give(&mut runner, P0, colorless(3));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => Some(GameAction::ChooseTarget {
                target: picks.next().map(|id| TargetRef::Object(*id)),
            }),
            WaitingFor::OptionalEffectChoice { .. } => {
                offers += 1;
                Some(GameAction::DecideOptionalEffect {
                    accept: offers <= casts,
                })
            }
            WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
            WaitingFor::CastOffer { .. } => Some(GameAction::GraveyardPaidCastChoice {
                choice: CastChoice::Cast,
            }),
            _ => None,
        });
        let life = [20, 23, 28][casts];
        assert_eq!(runner.life(P0), life, "{casts}");
        assert_eq!(
            names(&runner, P0, Zone::Exile),
            ["Quiet Lesson", "Quiet Verse"]
        );
        assert_eq!(zone(&runner, cat), Zone::Graveyard);
        let left = runner.state().players[0].mana_pool.total();
        assert_eq!(left, [3, 2, 0][casts]);
    }
}

// ---------------------------------------------------------------------------
// Saruman of Many Colors
// ---------------------------------------------------------------------------

const SARUMAN: &str = "Ward—Discard an enchantment, instant, or sorcery card.\nWhenever you cast your second spell each turn, each opponent mills two cards. When one or more cards are milled this way, exile target enchantment, instant, or sorcery card with equal or lesser mana value than that spell from an opponent's graveyard. Copy the exiled card. You may cast the copy without paying its mana cost.";

/// CR 603.12 + CR 707.12: o segundo feitiço mói os dois oponentes uma vez cada, e só então se
/// escolhe a carta, de valor de mana até o dele, no cemitério de um oponente.
#[test]
fn saruman_copies_a_card_no_bigger_than_the_second_spell() {
    for accept in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_creature_from_oracle(P0, "Saruman of Many Colors", 5, 4, SARUMAN);
        let mut buried = |player: PlayerId, name: &str, cost: u32| {
            scenario
                .add_spell_to_graveyard(player, name, false)
                .from_oracle_text("You gain 7 life.")
                .with_mana_cost(mana(cost, vec![]))
                .id()
        };
        let small = buried(P2, "Quiet Hymn", 3);
        let big = buried(P2, "Quiet Opera", 4);
        let own = buried(P0, "Quiet Hum", 1);
        let [first, second] = [("Quiet One", 5), ("Quiet Two", 3)].map(|(name, cost)| {
            scenario
                .add_spell_to_hand_from_oracle(P0, name, false, "You gain 1 life.")
                .with_mana_cost(mana(cost, vec![]))
                .id()
        });
        scenario.with_mana_pool(P0, colorless(8));
        let mut runner = scenario.build();
        cast(&mut runner, first);
        settle(&mut runner, |_| None);
        assert_eq!(runner.state().players[1].graveyard.len(), 0);
        cast(&mut runner, second);
        let mut asked = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                asked += 1;
                assert_eq!(
                    target_slots[0].legal_targets,
                    [TargetRef::Object(small)],
                    "not {big:?} nor {own:?}"
                );
                aim(TargetRef::Object(small))
            }
            WaitingFor::ChooseFromZoneChoice { cards, .. } => Some(GameAction::SelectCards {
                cards: if accept { cards.clone() } else { vec![] },
            }),
            _ => None,
        });
        assert!(asked <= 1);
        let state = runner.state();
        assert_eq!(
            [1, 2].map(|player: usize| state.players[player].graveyard.len()),
            [2, 3]
        );
        assert_eq!(zone(&runner, small), Zone::Exile);
        assert_eq!(runner.life(P0), if accept { 29 } else { 22 });
    }
}

// ---------------------------------------------------------------------------
// Avatar Destiny
// ---------------------------------------------------------------------------

const DESTINY: &str = "Enchant creature you control\nEnchanted creature gets +1/+1 for each creature card in your graveyard and is an Avatar in addition to its other types.\nWhen enchanted creature dies, mill cards equal to its power. Return this card to its owner's hand and up to one creature card milled this way to the battlefield under your control.";

/// CR 608.2c + CR 608.2h: mói pelo poder que a criatura tinha, volta para a mão e, se quiser,
/// traz uma das criaturas moídas, não uma que já estava no cemitério.
#[test]
fn avatar_destiny_comes_back_with_a_milled_creature() {
    for accept in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0]);
        let drake = scenario
            .add_creature_to_library_top(P0, "Quiet Drake", 4, 4)
            .id();
        scenario.add_card_to_library_top(P0, "Quiet Top");
        let old = scenario
            .add_creature_to_graveyard(P0, "Quiet Elder", 6, 6)
            .id();
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let destiny = scenario
            .add_enchantment_to_hand_from_oracle(P0, "Avatar Destiny", DESTINY)
            .with_subtypes(vec!["Aura"])
            .id();
        let doom = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Doom", true, "Destroy target creature.")
            .id();
        let mut runner = scenario.build();
        cast_at(&mut runner, destiny, &[TargetRef::Object(bear)]);
        assert_eq!(runner.state().objects[&bear].power, Some(3));
        cast(&mut runner, doom);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(bear)),
            WaitingFor::EffectZoneChoice { cards, .. } => {
                assert_eq!(cards, &[drake], "not {old:?}");
                Some(GameAction::SelectCards {
                    cards: if accept { vec![drake] } else { vec![] },
                })
            }
            _ => None,
        });
        assert_eq!(runner.state().players[0].library.len(), 11);
        assert_eq!(zone(&runner, destiny), Zone::Hand);
        let landed = if accept {
            Zone::Battlefield
        } else {
            Zone::Graveyard
        };
        assert_eq!(zone(&runner, drake), landed);
    }
}

// ---------------------------------------------------------------------------
// Mirrormind Crown
// ---------------------------------------------------------------------------

const CROWN: &str = "As long as this Equipment is attached to a creature, the first time you would create one or more tokens each turn, you may instead create that many tokens that are copies of equipped creature.\nEquip {2}";

/// CR 614.1a: só a primeira criação do turno, e só com o equipamento em uma criatura.
#[test]
fn mirrormind_crown_copies_the_equipped_creature_once_a_turn() {
    for attached in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let crown = scenario
            .add_artifact_from_oracle(P0, "Mirrormind Crown", CROWN)
            .with_subtypes(vec!["Equipment"])
            .id();
        let drills = [0, 1].map(|index| {
            scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    &format!("Quiet Drill {index}"),
                    false,
                    "Create two 1/1 white Soldier creature tokens.",
                )
                .id()
        });
        scenario.with_mana_pool(P0, colorless(2));
        let mut runner = scenario.build();
        if attached {
            assert!(activate(&mut runner, crown, 0));
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::TargetSelection { .. } | WaitingFor::EquipTarget { .. } => {
                    aim(TargetRef::Object(bear))
                }
                _ => None,
            });
        }
        let mut offers = 0;
        for drill in drills {
            cast(&mut runner, drill);
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::ReplacementChoice { .. } => {
                    offers += 1;
                    Some(GameAction::ChooseReplacement { index: 0 })
                }
                _ => None,
            });
        }
        let board = names(&runner, P0, Zone::Battlefield);
        let count = |name: &str| board.iter().filter(|other| *other == name).count();
        if attached {
            assert_eq!((count("Quiet Bear"), count("Soldier"), offers), (3, 2, 1));
        } else {
            assert_eq!((count("Quiet Bear"), count("Soldier"), offers), (1, 4, 0));
        }
    }
}

// ---------------------------------------------------------------------------
// Scion of Halaster
// ---------------------------------------------------------------------------

const SCION: &str = "Commander creatures you own have \"The first time you would draw a card each turn, instead look at the top two cards of your library. Put one of them into your graveyard and the other back on top of your library. Then draw a card.\"";

/// CR 614.6 + CR 121.6: só a primeira compra de cada turno, e só com a comandante em campo.
#[test]
fn scion_of_halaster_digs_before_the_first_draw() {
    for commander in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let captain = scenario.add_creature(P0, "Quiet Captain", 2, 2).id();
        scenario.add_enchantment_from_oracle(P0, "Scion of Halaster", SCION);
        let spells = [0, 1].map(|index| {
            scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    &format!("Quiet Study {index}"),
                    false,
                    "Draw a card.",
                )
                .id()
        });
        let mut runner = scenario.build();
        let object = runner.state_mut().objects.get_mut(&captain);
        object.expect("captain").is_commander = commander;
        engine::game::layers::evaluate_layers(runner.state_mut());
        let mut looked = vec![];
        for spell in spells {
            cast(&mut runner, spell);
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::DigChoice { cards, .. } => {
                    looked = cards.clone();
                    Some(GameAction::SelectCards {
                        cards: vec![cards[0]],
                    })
                }
                _ => None,
            });
        }
        let player = &runner.state().players[0];
        if commander {
            assert_eq!(looked.len(), 2);
            assert_eq!((player.library.len(), player.hand.len()), (9, 2));
            assert_eq!(zone(&runner, looked[0]), Zone::Graveyard);
            assert_eq!(zone(&runner, looked[1]), Zone::Hand);
        } else {
            assert!(looked.is_empty());
            assert_eq!((player.library.len(), player.hand.len()), (10, 2));
        }
    }
}

/// CR 701.20e + CR 608.2d: das duas olhadas, só a escolhida vai para o cemitério; a outra
/// continua no topo.
#[test]
fn only_one_of_the_two_cards_looked_at_is_buried() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0]);
    let glance = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Quiet Glance",
            false,
            "Look at the top two cards of your library. Put one of them into your graveyard.",
        )
        .id();
    let mut runner = scenario.build();
    let top = runner.state().players[0].library[0];
    cast(&mut runner, glance);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::DigChoice { cards, .. } => Some(GameAction::SelectCards {
            cards: vec![cards[1]],
        }),
        _ => None,
    });
    let player = &runner.state().players[0];
    assert_eq!((player.library.len(), player.graveyard.len()), (11, 2));
    assert_eq!(player.library[0], top);
}

// ---------------------------------------------------------------------------
// Firesong and Sunspeaker
// ---------------------------------------------------------------------------

const FIRESONG: &str = "Red instant and sorcery spells you control have lifelink.\nWhenever a white instant or sorcery spell causes you to gain life, Firesong and Sunspeaker deals 3 damage to target creature or player.";

/// CR 119.9: o feitiço branco de um oponente não faz você ganhar vida por ele, e o azul não conta.
#[test]
fn firesong_answers_only_life_from_a_white_spell() {
    for (color, answers) in [(ManaColor::White, true), (ManaColor::Blue, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_creature_from_oracle(P0, "Firesong and Sunspeaker", 4, 6, FIRESONG);
        let well = scenario
            .add_artifact_from_oracle(P0, "Quiet Well", "{T}: You gain 1 life.")
            .with_color(vec![ManaColor::White])
            .id();
        let balm = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Balm", true, "You gain 2 life.")
            .with_color(vec![color])
            .id();
        let mut runner = scenario.build();
        let aimed = |runner: &GameRunner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => aim(TargetRef::Player(P1)),
            _ => None,
        };
        assert!(activate(&mut runner, well, 0));
        settle(&mut runner, aimed);
        assert_eq!(runner.life(P1), 20);
        cast(&mut runner, balm);
        settle(&mut runner, aimed);
        assert_eq!(
            (runner.life(P0), runner.life(P1)),
            (23, if answers { 17 } else { 20 })
        );
    }
}

// ---------------------------------------------------------------------------
// Neerdiv, Devious Diver
// ---------------------------------------------------------------------------

const NEERDIV: &str = "Whenever Neerdiv becomes tapped, target player mills cards equal to its power.\nWhenever you cast a spell from your graveyard or activate an ability of a card in your graveyard, draw a card and put a +1/+1 counter on Neerdiv.";

/// CR 602.1 + CR 113.6: a habilidade de uma carta no cemitério conta mesmo exilando a carta como
/// custo; a de uma permanente e a de um cemitério alheio, não.
#[test]
fn neerdiv_counts_casts_and_activations_from_the_graveyard() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let neerdiv = scenario
        .add_creature_from_oracle(P0, "Neerdiv, Devious Diver", 2, 2, NEERDIV)
        .id();
    let relic = scenario
        .add_artifact_to_graveyard(P0, "Quiet Relic")
        .from_oracle_text("Exile this card from your graveyard: You gain 1 life.")
        .id();
    let verse = scenario
        .add_spell_to_graveyard(P0, "Quiet Verse", false)
        .from_oracle_text_with_keywords(&["Flashback {0}"], "You gain 1 life.\nFlashback {0}")
        .id();
    let well = scenario
        .add_artifact_from_oracle(P0, "Quiet Well", "{T}: You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    let seen = |runner: &GameRunner| {
        (
            runner.state().players[0].hand.len(),
            counters(runner, neerdiv, &CounterType::Plus1Plus1),
        )
    };
    assert!(activate(&mut runner, well, 0));
    settle(&mut runner, |_| None);
    assert_eq!(seen(&runner), (0, 0));
    assert!(activate(&mut runner, relic, 0));
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, relic), Zone::Exile);
    assert_eq!(seen(&runner), (1, 1));
    cast(&mut runner, verse);
    settle(&mut runner, |_| None);
    assert_eq!(seen(&runner), (2, 2));
    assert_eq!(runner.life(P0), 23);
}

// ---------------------------------------------------------------------------
// Rigo, Streetwise Mentor
// ---------------------------------------------------------------------------

const RIGO: &str = "Rigo enters with a shield counter on it. (If it would be dealt damage or destroyed, remove a shield counter from it instead.)\nWhenever you attack a player or planeswalker with one or more creatures with power 1 or less, draw a card.";

/// CR 508.1b + CR 603.2c: uma vez por jogador ou planeswalker atacado, contando só as criaturas
/// de poder 1 ou menos.
#[test]
fn rigo_draws_for_each_player_or_planeswalker_attacked_by_small_creatures() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_creature_from_oracle(P0, "Rigo, Streetwise Mentor", 2, 2, RIGO);
    let small: Vec<ObjectId> = (0..3)
        .map(|index| {
            scenario
                .add_creature(P0, &format!("Quiet Mouse {index}"), 1, 1)
                .id()
        })
        .collect();
    let big = scenario.add_creature(P0, "Quiet Giant", 5, 5).id();
    let walker = scenario
        .add_planeswalker_from_oracle(P2, "Quiet Walker", "Quiet", 9, "+1: You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    to_attack(&mut runner, P0);
    attack(
        &mut runner,
        vec![
            (small[0], AttackTarget::Player(P1)),
            (small[1], AttackTarget::Player(P1)),
            (small[2], AttackTarget::Planeswalker(walker)),
            (big, AttackTarget::Player(P2)),
        ],
    );
    settle(&mut runner, |_| None);
    assert_eq!(runner.state().players[0].hand.len(), 2);
}

// ---------------------------------------------------------------------------
// Arboria
// ---------------------------------------------------------------------------

const ARBORIA: &str = "Creatures can't attack a player unless that player cast a spell or put a nontoken permanent onto the battlefield during their last turn.";

/// CR 508.1c: quem conjurou ou pôs uma permanente não ficha em campo no próprio último turno pode
/// ser atacado; quem não fez nada, não. Uma ficha não conta.
#[test]
fn arboria_shelters_whoever_did_nothing_on_their_last_turn() {
    for (act, open) in [
        ("spell", true),
        ("land", true),
        ("token", false),
        ("", false),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        scenario.add_enchantment_from_oracle(P1, "Arboria", ARBORIA);
        scenario.add_creature(P1, "Quiet Bear", 2, 2);
        let spell = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Balm", true, "You gain 2 life.")
            .id();
        let land = scenario.add_land_to_hand(P0, "Quiet Field").id();
        let mint = scenario
            .add_artifact_from_oracle(
                P0,
                "Quiet Mint",
                "{T}: Create a 1/1 white Soldier creature token.",
            )
            .id();
        let mut runner = scenario.build();
        match act {
            "spell" => cast(&mut runner, spell),
            "land" => {
                let card_id = runner.state().objects[&land].card_id;
                runner
                    .act(GameAction::PlayLand {
                        object_id: land,
                        card_id,
                    })
                    .expect("plays");
            }
            "token" => assert!(activate(&mut runner, mint, 0)),
            _ => {}
        }
        let mut targets = vec![];
        play_until(&mut runner, at(P1, Phase::PostCombatMain), |runner| {
            if let WaitingFor::DeclareAttackers {
                player: P1,
                valid_attack_targets_by_attacker: Some(each),
                ..
            } = &runner.state().waiting_for
            {
                targets = each.values().flatten().cloned().collect();
            }
            None
        });
        assert_eq!(targets.contains(&AttackTarget::Player(P0)), open, "{act}");
    }
}

// ---------------------------------------------------------------------------
// Frantic Scapegoat
// ---------------------------------------------------------------------------

const SCAPEGOAT: &str = "Haste\nWhen this creature enters, suspect it. (It has menace and can't block.)\nWhenever one or more other creatures you control enter, if this creature is suspected, you may suspect one of the other creatures. If you do, this creature is no longer suspected.";

/// CR 701.60a + CR 608.2d: a escolhida é uma das que entraram juntas, e só quem aceita deixa de
/// ser suspeito.
#[test]
fn frantic_scapegoat_passes_the_blame_to_a_newcomer() {
    for accept in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let old = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let goat = scenario
            .add_creature_to_hand_from_oracle(P0, "Frantic Scapegoat", 1, 1, SCAPEGOAT)
            .id();
        let drill = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Quiet Drill",
                false,
                "Create two 1/1 white Soldier creature tokens.",
            )
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, goat);
        settle(&mut runner, |_| None);
        assert!(runner.state().objects[&goat].is_suspected);
        cast(&mut runner, drill);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept })
            }
            WaitingFor::ChooseObjectsSelection { eligible, .. } => {
                assert!(eligible.len() == 2 && !eligible.contains(&TargetRef::Object(old)));
                Some(GameAction::SelectTargets {
                    targets: vec![eligible[0].clone()],
                })
            }
            _ => None,
        });
        let state = runner.state();
        assert_eq!(state.objects[&goat].is_suspected, !accept);
        assert!(!state.objects[&old].is_suspected);
        let blamed = state
            .objects
            .values()
            .filter(|object| object.is_token && object.is_suspected)
            .count();
        assert_eq!(blamed, usize::from(accept));
    }
}

// ---------------------------------------------------------------------------
// Optimus Prime, Autobot Leader
// ---------------------------------------------------------------------------

const OPTIMUS: &str = "Living metal (During your turn, this Vehicle is also a creature.)\nTrample\nWhenever you attack, bolster 2. The chosen creature gains trample until end of turn. When that creature deals combat damage to a player this turn, convert Optimus Prime.";

/// O verso e o poder e a resistência impressos do Optimus.
fn other_side(runner: &mut GameRunner, optimus: ObjectId) {
    let object = runner.state_mut().objects.get_mut(&optimus).expect("him");
    object.back_face = Some(other_face("Optimus Prime, Hero", vec![CoreType::Creature]));
    object.power = Some(6);
    object.toughness = Some(8);
    object.base_power = Some(6);
    object.base_toughness = Some(8);
}

/// CR 603.7 + CR 701.39a: a criatura reforçada, e não outra atacante, converte o Optimus quando
/// causa dano de combate a um jogador.
#[test]
fn optimus_converts_when_the_bolstered_creature_connects() {
    for blocked in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let optimus = scenario
            .add_artifact_from_oracle(P0, "Optimus Prime, Autobot Leader", OPTIMUS)
            .with_subtypes(vec!["Vehicle"])
            .id();
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let elk = scenario.add_creature(P0, "Quiet Elk", 3, 3).id();
        let wall = scenario.add_creature(P1, "Quiet Wall", 0, 9).id();
        let mut runner = scenario.build();
        other_side(&mut runner, optimus);
        to_attack(&mut runner, P0);
        attack(
            &mut runner,
            vec![
                (bear, AttackTarget::Player(P1)),
                (elk, AttackTarget::Player(P1)),
            ],
        );
        play_until(
            &mut runner,
            at(P0, Phase::PostCombatMain),
            |runner| match &runner.state().waiting_for {
                WaitingFor::DeclareBlockers { .. } => Some(GameAction::DeclareBlockers {
                    assignments: if blocked { vec![(wall, bear)] } else { vec![] },
                }),
                _ => None,
            },
        );
        assert_eq!(counters(&runner, bear, &CounterType::Plus1Plus1), 2);
        assert_eq!(runner.life(P1), if blocked { 17 } else { 13 });
        assert_eq!(runner.state().objects[&optimus].transformed, !blocked);
    }
}

/// CR 701.39a: com empate, quem escolhe é o controlador, e é a escolhida que ganha atropelar.
#[test]
fn optimus_lets_you_break_the_tie() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let optimus = scenario
        .add_artifact_from_oracle(P0, "Optimus Prime, Autobot Leader", OPTIMUS)
        .id();
    let cubs = [0, 1].map(|index| {
        scenario
            .add_creature(P0, &format!("Quiet Cub {index}"), 2, 2)
            .id()
    });
    let mut runner = scenario.build();
    other_side(&mut runner, optimus);
    to_attack(&mut runner, P0);
    attack(
        &mut runner,
        cubs.iter()
            .map(|cub| (*cub, AttackTarget::Player(P1)))
            .collect(),
    );
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseFromZoneChoice { .. } => Some(GameAction::SelectCards {
            cards: vec![cubs[1]],
        }),
        _ => None,
    });
    let trample = |id: ObjectId| {
        runner.state().objects[&id].has_keyword(&engine::types::keywords::Keyword::Trample)
    };
    assert_eq!(cubs.map(trample), [false, true]);
    play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
    assert!(runner.state().objects[&optimus].transformed);
}

// ---------------------------------------------------------------------------
// Hurkyl, Master Wizard
// ---------------------------------------------------------------------------

const HURKYL: &str = "At the beginning of your end step, if you've cast a noncreature spell this turn, reveal the top five cards of your library. For each card type among noncreature spells you've cast this turn, you may put a card of that type from among the revealed cards into your hand. Put the rest on the bottom of your library in a random order.";

/// CR 205.2a + CR 608.2d: uma carta por tipo entre os feitiços não criatura conjurados no turno.
#[test]
fn hurkyl_takes_one_card_per_type_cast() {
    for artifact_too in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0]);
        scenario.add_creature_from_oracle(P0, "Hurkyl, Master Wizard", 2, 4, HURKYL);
        scenario.add_land_to_library_top(P0, "Quiet Field");
        scenario.add_creature_to_library_top(P0, "Quiet Bear", 2, 2);
        let relic = scenario
            .add_creature_to_library_top(P0, "Quiet Relic", 0, 0)
            .as_artifact()
            .id();
        let hymns = [0, 1].map(|index| {
            scenario
                .add_spell_to_library_top(P0, &format!("Quiet Hymn {index}"), true)
                .id()
        });
        let balm = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Balm", true, "You gain 2 life.")
            .id();
        let trinket = scenario
            .add_artifact_to_hand_from_oracle(P0, "Quiet Trinket", "{T}: You gain 1 life.")
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, balm);
        settle(&mut runner, |_| None);
        if artifact_too {
            cast(&mut runner, trinket);
            settle(&mut runner, |_| None);
        }
        let held = runner.state().players[0].hand.len();
        let mut refused = false;
        for _ in 0..200 {
            if at(P0, Phase::End)(&runner) {
                break;
            }
            if matches!(
                runner.state().waiting_for,
                WaitingFor::ChooseFromZoneChoice { .. }
            ) {
                // Dois de um mesmo tipo não valem.
                refused = runner
                    .act(GameAction::SelectCards {
                        cards: hymns.to_vec(),
                    })
                    .is_err();
                let mut cards = vec![hymns[0]];
                if artifact_too {
                    cards.push(relic);
                }
                runner
                    .act(GameAction::SelectCards { cards })
                    .expect("one per type");
            } else {
                runner.act(GameAction::PassPriority).unwrap_or_else(|_| {
                    runner
                        .act(GameAction::DeclareAttackers {
                            attacks: vec![],
                            bands: vec![],
                        })
                        .expect("moves on")
                });
            }
        }
        assert!(refused);
        let player = &runner.state().players[0];
        let taken = if artifact_too { 2 } else { 1 };
        assert_eq!(player.hand.len(), held + taken);
        assert_eq!(player.library.len(), 17 - taken);
        assert_eq!(zone(&runner, hymns[0]), Zone::Hand);
        assert_eq!(
            zone(&runner, relic),
            if artifact_too {
                Zone::Hand
            } else {
                Zone::Library
            }
        );
    }
}

// ---------------------------------------------------------------------------
// Blade of Shared Souls
// ---------------------------------------------------------------------------

const BLADE: &str = "For Mirrodin! (When this Equipment enters, create a 2/2 red Rebel creature token, then attach this to it.)\nWhenever this Equipment becomes attached to a creature, for as long as this Equipment remains attached to it, you may have that creature become a copy of another target creature you control.\nEquip {2}";

/// CR 707.2 + CR 611.2b: a cópia dura enquanto o equipamento estiver nela.
#[test]
fn blade_of_shared_souls_copies_only_while_attached() {
    for accept in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let giant = scenario.add_creature(P0, "Quiet Giant", 7, 7).id();
        let blade = scenario
            .add_artifact_from_oracle(P0, "Blade of Shared Souls", BLADE)
            .with_subtypes(vec!["Equipment"])
            .id();
        scenario.with_mana_pool(P0, colorless(4));
        let mut runner = scenario.build();
        let equip = |runner: &mut GameRunner, host: ObjectId, other: ObjectId, accept: bool| {
            let index = runner.state().objects[&blade].abilities.len() - 1;
            assert!(activate(runner, blade, index));
            settle(runner, |runner| match &runner.state().waiting_for {
                WaitingFor::TargetSelection { .. } | WaitingFor::EquipTarget { .. } => {
                    aim(TargetRef::Object(host))
                }
                WaitingFor::TriggerTargetSelection { .. } => aim(TargetRef::Object(other)),
                WaitingFor::OptionalEffectChoice { .. } => {
                    Some(GameAction::DecideOptionalEffect { accept })
                }
                _ => None,
            });
        };
        equip(&mut runner, bear, giant, accept);
        let seen = |runner: &GameRunner| {
            let object = &runner.state().objects[&bear];
            (object.name.clone(), object.power)
        };
        let copied = ("Quiet Giant".to_string(), Some(7));
        let printed = ("Quiet Bear".to_string(), Some(2));
        assert_eq!(seen(&runner), if accept { copied } else { printed.clone() });
        equip(&mut runner, giant, bear, false);
        assert_eq!(seen(&runner), printed);
    }
}

// ---------------------------------------------------------------------------
// Scheming Fence
// ---------------------------------------------------------------------------

const FENCE: &str = "As this creature enters, you may choose a nonland permanent.\nActivated abilities of the chosen permanent can't be activated.\nThis creature has all activated abilities of the chosen permanent except for loyalty abilities. You may spend mana as though it were mana of any color to activate those abilities.";

/// CR 614.12a + CR 602.5: a escolhida perde o uso das habilidades; o Fence as tem, menos as de
/// lealdade, e paga com mana de qualquer cor. Sem escolha, nada muda.
#[test]
fn scheming_fence_borrows_the_chosen_permanents_abilities() {
    for choose in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let well = scenario
            .add_artifact_from_oracle(P0, "Quiet Well", "{W}: You gain 3 life.")
            .id();
        let fence = scenario
            .add_creature_to_hand_from_oracle(P0, "Scheming Fence", 2, 3, FENCE)
            .id();
        scenario.with_mana_pool(P0, pool(ManaType::Red, 1));
        let mut runner = scenario.build();
        cast(&mut runner, fence);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseObjectsSelection { eligible, .. } => {
                assert!(eligible.contains(&TargetRef::Object(well)));
                Some(GameAction::SelectTargets {
                    targets: if choose {
                        vec![TargetRef::Object(well)]
                    } else {
                        vec![]
                    },
                })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, fence), Zone::Battlefield);
        assert!(!activate(&mut runner, well, 0));
        assert_eq!(activate(&mut runner, fence, 0), choose);
        settle(&mut runner, |_| None);
        assert_eq!(runner.life(P0), if choose { 23 } else { 20 });
        give(&mut runner, P0, pool(ManaType::White, 1));
        assert_eq!(activate(&mut runner, well, 0), !choose);
    }
}

// ---------------------------------------------------------------------------
// Arcanum Wings
// ---------------------------------------------------------------------------

const WINGS: &str = "Enchant creature\nEnchanted creature has flying.\nAura swap {2}{U} ({2}{U}: Exchange this Aura with an Aura card in your hand.)";

/// CR 702.65a + CR 702.65b: as duas trocam de lugar juntas; sem Aura na mão nada acontece.
#[test]
fn arcanum_wings_swaps_with_an_aura_in_hand() {
    for held in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let wings = scenario
            .add_enchantment_to_hand_from_oracle(P0, "Arcanum Wings", WINGS)
            .with_subtypes(vec!["Aura"])
            .id();
        let might = held.then(|| {
            scenario
                .add_enchantment_to_hand_from_oracle(
                    P0,
                    "Quiet Might",
                    "Enchant creature\nEnchanted creature gets +2/+2.",
                )
                .with_subtypes(vec!["Aura"])
                .id()
        });
        let mut runner = scenario.build();
        cast_at(&mut runner, wings, &[TargetRef::Object(bear)]);
        let mut purse = colorless(2);
        purse.extend(pool(ManaType::Blue, 1));
        give(&mut runner, P0, purse);
        let index = runner.state().objects[&wings].abilities.len() - 1;
        assert!(activate(&mut runner, wings, index));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                assert_eq!(cards, &[might.expect("held")]);
                Some(GameAction::SelectCards {
                    cards: cards.clone(),
                })
            }
            _ => None,
        });
        let object = &runner.state().objects[&bear];
        let power = object.power;
        if let Some(might) = might {
            assert_eq!(zone(&runner, wings), Zone::Hand);
            assert_eq!(zone(&runner, might), Zone::Battlefield);
            assert_eq!((power, object.attachments.to_vec()), (Some(4), vec![might]));
        } else {
            assert_eq!(zone(&runner, wings), Zone::Battlefield);
            assert_eq!((power, object.attachments.to_vec()), (Some(2), vec![wings]));
        }
    }
}

// ---------------------------------------------------------------------------
// Sasaya, Orochi Ascendant
// ---------------------------------------------------------------------------

const SASAYA: &str =
    "Reveal your hand: If you have seven or more land cards in your hand, flip Sasaya.";
const ESSENCE: &str = "Whenever a land you control is tapped for mana, add an additional one mana of any type that land produced for each other land you control with the same name as it.";

/// CR 710.4 + CR 602.1a: revelar a mão é o custo, e sete terrenos nela viram a carta.
#[test]
fn sasaya_flips_with_seven_lands_in_hand() {
    for lands in [7, 6] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let sasaya = scenario
            .add_creature_from_oracle(P0, "Sasaya, Orochi Ascendant", 2, 3, SASAYA)
            .id();
        for index in 0..lands {
            scenario.add_land_to_hand(P0, &format!("Quiet Field {index}"));
        }
        scenario.add_creature_to_hand(P0, "Quiet Bear", 2, 2);
        let mut runner = scenario.build();
        let mut essence = other_face("Sasaya's Essence", vec![CoreType::Enchantment]);
        essence.layout_kind = Some(engine::types::card::LayoutKind::Flip);
        runner
            .state_mut()
            .objects
            .get_mut(&sasaya)
            .expect("sasaya")
            .back_face = Some(essence);
        assert!(activate(&mut runner, sasaya, 0));
        settle(&mut runner, |_| None);
        assert_eq!(runner.state().objects[&sasaya].flipped, lands == 7);
    }
}

/// CR 106.12a: uma mana a mais por outro terreno seu de mesmo nome, e não pelos de outro nome nem
/// pelos do oponente.
#[test]
fn sasayas_essence_echoes_for_each_namesake() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Sasaya's Essence", ESSENCE);
    let forests = [0; 3].map(|_| scenario.add_basic_land(P0, ManaColor::Green));
    let plains = scenario.add_basic_land(P0, ManaColor::White);
    scenario.add_basic_land(P1, ManaColor::White);
    let mut runner = scenario.build();
    for (land, total) in [(plains, 1), (forests[0], 4)] {
        let tap =
            engine::game::mana_sources::activatable_mana_actions_for_player(runner.state(), P0)
                .into_iter()
                .find(|action| match action {
                    GameAction::TapLandForMana { selection }
                    | GameAction::ActivateManaSource { selection } => {
                        selection.source.object_id == land
                    }
                    GameAction::ActivateAbility { source_id, .. } => *source_id == land,
                    _ => false,
                })
                .expect("a mana ability");
        runner.act(tap).expect("taps");
        settle(&mut runner, |_| None);
        assert_eq!(runner.state().players[0].mana_pool.total(), total);
    }
}
