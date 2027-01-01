//! Cobertura de cartas, 01/01/2027: disputa de alvos, processos repetidos inteiros, pilhas viradas
//! e cartas emprestadas por um turno.

use engine::game::combat::AttackTarget;
use engine::game::layers::evaluate_layers;
use engine::game::planechase::{active_plane, PlanarDieFace};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::scenario_db::GameScenarioDbExt;
use engine::types::ability::{Sector, TargetRef};
use engine::types::actions::{CastChoice, GameAction};
use engine::types::card_type::Supertype;
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;
use engine::types::format::GameFormat;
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
// Regna, the Redeemer
// ---------------------------------------------------------------------------

const REGNA: &str = "Partner with Krav, the Unredeemed (When this creature enters, target player may put Krav into their hand from their library, then shuffle.)\nFlying\nAt the beginning of each end step, if your team gained life this turn, create two 1/1 white Warrior creature tokens.";

/// CR 102.3 + CR 119.3: conta a vida que o seu lado ganhou, em qualquer turno; a dos oponentes não.
#[test]
fn regna_answers_life_gained_by_your_side() {
    for (gainer, warriors) in [(Some(P0), 2), (Some(P1), 0), (None, 0)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_creature_from_oracle(P0, "Regna, the Redeemer", 4, 4, REGNA);
        let balm = scenario
            .add_spell_to_hand_from_oracle(
                gainer.unwrap_or(P2),
                "Quiet Balm",
                true,
                "You gain 5 life.",
            )
            .id();
        let mut runner = scenario.build();
        // O ganho é no turno de um oponente, e a habilidade vale no fim de cada turno.
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        if let Some(gainer) = gainer {
            play_until(
                &mut runner,
                |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == gainer),
                |_| None,
            );
            cast(&mut runner, balm);
            settle(&mut runner, |_| None);
        }
        play_until(&mut runner, at(P2, Phase::Upkeep), |_| None);
        let found = names(&runner, P0, Zone::Battlefield)
            .iter()
            .filter(|name| *name == "Warrior")
            .count();
        assert_eq!(found, warriors, "{gainer:?}");
    }
}

// ---------------------------------------------------------------------------
// Calamity, Galloping Inferno
// ---------------------------------------------------------------------------

const CALAMITY: &str = "Haste\nWhenever Calamity attacks while saddled, choose a nonlegendary creature that saddled it this turn and create a tapped and attacking token that's a copy of it. Sacrifice that token at the beginning of the next end step. Repeat this process once.\nSaddle 1";

/// CR 608.2c + CR 702.171c: duas fichas, uma por vez, de quem a selou e não é lendário; no fim do
/// turno as duas saem.
#[test]
fn calamity_copies_its_riders_twice() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let calamity = scenario
        .add_creature(P0, "Calamity, Galloping Inferno", 4, 6)
        .from_oracle_text_with_keywords(&["haste", "saddle"], CALAMITY)
        .id();
    let riders = [
        scenario.add_creature(P0, "Quiet Rider", 2, 2).id(),
        scenario.add_creature(P0, "Quiet Scout", 1, 1).id(),
    ];
    let bystander = scenario.add_creature(P0, "Quiet Elk", 3, 3).id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::SaddleMount {
            mount_id: calamity,
            creature_ids: vec![],
        })
        .expect("announces");
    runner
        .act(GameAction::SaddleMount {
            mount_id: calamity,
            creature_ids: riders.to_vec(),
        })
        .expect("saddles");
    settle(&mut runner, |_| None);
    to_attack(&mut runner, P0);
    attack(&mut runner, vec![(calamity, AttackTarget::Player(P1))]);
    let mut picks = riders.into_iter();
    play_until(
        &mut runner,
        |runner| quiet(runner) && !matches!(runner.state().phase, Phase::BeginCombat),
        |runner| match &runner.state().waiting_for {
            WaitingFor::OrderTriggers { triggers, .. } => Some(GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            }),
            WaitingFor::ChooseObjectsSelection { eligible, .. } => {
                assert!(!eligible.contains(&TargetRef::Object(bystander)));
                Some(GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(picks.next().expect("two passes"))],
                })
            }
            _ => None,
        },
    );
    let board = |runner: &GameRunner| {
        let all = names(runner, P0, Zone::Battlefield);
        ["Quiet Rider", "Quiet Scout"].map(|name| all.iter().filter(|n| *n == name).count())
    };
    assert_eq!(board(&runner), [2, 2]);
    play_until(&mut runner, at(P1, Phase::Upkeep), |runner| {
        match &runner.state().waiting_for {
            WaitingFor::OrderTriggers { triggers, .. } => Some(GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            }),
            _ => None,
        }
    });
    assert_eq!(board(&runner), [1, 1]);
}

// ---------------------------------------------------------------------------
// Verdant Mastery
// ---------------------------------------------------------------------------

const MASTERY: &str = "You may pay {3}{G} rather than pay this spell's mana cost.\nSearch your library for up to four basic land cards and reveal them. Put one of them onto the battlefield tapped under an opponent's control if the {3}{G} cost was paid. Put two of them onto the battlefield tapped under your control and the rest into your hand. Then shuffle.";

/// CR 118.9 + CR 608.2c: só no custo menor um oponente leva um terreno; dois ficam com você e o
/// resto vai para a mão.
#[test]
fn verdant_mastery_shares_a_land_only_for_the_cheap_cost() {
    for cheap in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0]);
        let forests: Vec<ObjectId> = (0..5)
            .map(|_| {
                scenario
                    .add_land_to_library_top(P0, "Forest")
                    .with_subtypes(vec!["Forest"])
                    .id()
            })
            .collect();
        let mastery = scenario
            .add_spell_to_hand_from_oracle(P0, "Verdant Mastery", false, MASTERY)
            .with_mana_cost(mana(5, vec![ManaCostShard::Green]))
            .id();
        let mut purse = colorless(if cheap { 3 } else { 5 });
        purse.extend(pool(ManaType::Green, 1));
        scenario.with_mana_pool(P0, purse);
        let mut runner = scenario.build();
        for forest in &forests {
            let object = runner.state_mut().objects.get_mut(forest).expect("a card");
            object.card_types.supertypes = vec![Supertype::Basic];
            object.base_card_types = object.card_types.clone();
        }
        cast(&mut runner, mastery);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => Some(GameAction::DecideOptionalCost {
                index: usize::from(!cheap),
            }),
            WaitingFor::SearchChoice { cards, .. } => Some(GameAction::SelectCards {
                cards: cards[..4].to_vec(),
            }),
            WaitingFor::NamedChoice { options, .. } => Some(GameAction::ChooseOption {
                choice: options.last().expect("two opponents").clone(),
            }),
            WaitingFor::ChooseFromZoneChoice { cards, count, .. } => {
                Some(GameAction::SelectCards {
                    cards: cards[..*count].to_vec(),
                })
            }
            _ => None,
        });
        let held = |player: PlayerId| {
            runner
                .state()
                .battlefield
                .iter()
                .map(|id| &runner.state().objects[id])
                .filter(|object| object.controller == player && object.tapped)
                .count()
        };
        assert_eq!([held(P0), held(P1), held(P2)], [2, 0, usize::from(cheap)]);
        assert_eq!(
            names(&runner, P0, Zone::Hand).len(),
            if cheap { 1 } else { 2 }
        );
        assert_eq!(runner.state().players[0].library.len(), 13);
    }
}

// ---------------------------------------------------------------------------
// Become Anonymous
// ---------------------------------------------------------------------------

const ANONYMOUS: &str = "Exile target nontoken creature you own and the top two cards of your library in a face-down pile, shuffle that pile, then cloak those cards. They enter tapped. (To cloak a card, put it onto the battlefield face down as a 2/2 creature with ward {2}. Turn it face up any time for its mana cost if it's a creature card.)";

/// CR 701.58a: a criatura e as duas do topo voltam viradas para baixo, viradas de lado, 2/2 com
/// ward.
#[test]
fn become_anonymous_hides_the_creature_among_two_cards() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0]);
    let bear = scenario.add_creature(P0, "Quiet Bear", 4, 4).id();
    let anonymous = scenario
        .add_spell_to_hand_from_oracle(P0, "Become Anonymous", true, ANONYMOUS)
        .id();
    let mut runner = scenario.build();
    let top: Vec<ObjectId> = runner.state().players[0]
        .library
        .iter()
        .take(3)
        .copied()
        .collect();
    cast_at(&mut runner, anonymous, &[TargetRef::Object(bear)]);
    for id in [bear, top[0], top[1]] {
        let object = &runner.state().objects[&id];
        assert_eq!(object.zone, Zone::Battlefield);
        assert!(object.face_down && object.tapped);
        assert_eq!((object.power, object.toughness), (Some(2), Some(2)));
        assert!(object
            .keywords
            .iter()
            .any(|keyword| matches!(keyword, Keyword::Ward(_))));
    }
    assert_eq!(zone(&runner, top[2]), Zone::Library);
}

// ---------------------------------------------------------------------------
// Apple of Eden, Isu Relic
// ---------------------------------------------------------------------------

const APPLE: &str = "{T}, Pay 4 life, Sacrifice Apple of Eden: Look at target opponent's hand and exile those cards face down. You may play those cards this turn, and mana of any type can be spent to cast them. Until end of turn, whenever you play a land or cast a spell this way, its owner draws a card. At the beginning of the next end step, return the exiled cards to their owner's hand. Activate only as a sorcery.";

/// CR 611.2a + CR 603.7b: as cartas do oponente podem ser jogadas neste turno com mana de qualquer
/// tipo, cada uma jogada dá uma carta ao dono, e as não jogadas voltam para a mão dele.
#[test]
fn apple_of_eden_borrows_a_hand_for_the_turn() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let apple = scenario
        .add_artifact_from_oracle(P0, "Apple of Eden, Isu Relic", APPLE)
        .id();
    let bear = scenario
        .add_creature_to_hand(P1, "Quiet Bear", 2, 2)
        .with_mana_cost(mana(0, vec![ManaCostShard::Green]))
        .id();
    let grove = scenario.add_land_to_hand(P1, "Quiet Grove").id();
    let kept = scenario
        .add_creature_to_hand(P1, "Quiet Giant", 7, 7)
        .with_mana_cost(mana(9, vec![]))
        .id();
    let own = scenario.add_creature_to_hand(P0, "Quiet Elk", 1, 1).id();
    scenario.with_mana_pool(P0, pool(ManaType::Blue, 1));
    let mut runner = scenario.build();
    assert!(activate(&mut runner, apple, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Player(P1)),
        _ => None,
    });
    assert_eq!(runner.life(P0), 16);
    for card in [bear, grove, kept] {
        assert_eq!(zone(&runner, card), Zone::Exile);
    }
    cast(&mut runner, bear);
    settle(&mut runner, |_| None);
    assert_eq!(runner.state().players[1].hand.len(), 1);
    let card_id = runner.state().objects[&grove].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: grove,
            card_id,
        })
        .expect("plays the land");
    settle(&mut runner, |_| None);
    assert_eq!(runner.state().players[1].hand.len(), 2);
    cast(&mut runner, own);
    settle(&mut runner, |_| None);
    assert_eq!(runner.state().players[1].hand.len(), 2, "your own card");
    play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
    assert_eq!(zone(&runner, kept), Zone::Hand);
    assert_eq!(zone(&runner, bear), Zone::Battlefield);
    assert_eq!(zone(&runner, grove), Zone::Battlefield);
    assert_eq!(runner.state().objects[&bear].controller, P0);
}

// ---------------------------------------------------------------------------
// Psychic Battle
// ---------------------------------------------------------------------------

const BATTLE: &str = "Whenever a player chooses one or more targets, each player reveals the top card of their library. The player who reveals the card with the greatest mana value may change the target or targets. If two or more cards are tied for greatest, the target or targets remain unchanged. Changing targets this way doesn't trigger abilities of permanents named Psychic Battle.";

/// CR 601.2c + CR 115.7: uma disputa por feitiço; só quem revela sozinho o maior valor de mana pode
/// trocar os alvos, e no empate nada muda.
#[test]
fn psychic_battle_lets_the_greatest_card_change_the_targets() {
    for (tops, changer) in [
        ([1, 5, 3], Some(P1)),
        ([1, 5, 5], None),
        ([4, 2, 3], Some(P0)),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_enchantment_from_oracle(P2, "Psychic Battle", BATTLE);
        for (player, value) in [P0, P1, P2].into_iter().zip(tops) {
            scenario
                .add_creature_to_library_top(player, "Quiet Card", 1, 1)
                .with_mana_cost(mana(value, vec![]));
        }
        let sting = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Quiet Sting",
                true,
                "Quiet Sting deals 3 damage to target player.",
            )
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, sting);
        let mut asked = Vec::new();
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Player(P1)),
            WaitingFor::OptionalEffectChoice { player, .. } => {
                asked.push(*player);
                accept()
            }
            WaitingFor::RetargetChoice { .. } => Some(GameAction::RetargetSpell {
                new_targets: vec![Some(TargetRef::Player(P2))],
            }),
            _ => None,
        });
        assert_eq!(asked, changer.into_iter().collect::<Vec<_>>());
        let lives = [P0, P1, P2].map(|player| runner.life(player));
        let hit = if changer.is_some() {
            [20, 20, 17]
        } else {
            [20, 17, 20]
        };
        assert_eq!(lives, hit);
        for player in &runner.state().players {
            assert_eq!(player.library.len(), 1, "the cards stay on top");
        }
    }
}

// ---------------------------------------------------------------------------
// Magar of the Magic Strings
// ---------------------------------------------------------------------------

const MAGAR: &str = "{1}{B}{R}: Note the name of target instant or sorcery card in your graveyard and put it onto the battlefield face down. It's a 3/3 creature with \"Whenever this creature deals combat damage to a player, you may create a copy of the card with the noted name. You may cast the copy without paying its mana cost\" and \"If this creature would leave the battlefield, exile it instead of putting it anywhere else.\"";

/// CR 708.2a + CR 707.12: o feitiço vira uma criatura 3/3 virada para baixo; a cada dano de
/// combate a jogador, uma cópia dele é conjurada de graça, e ao sair de campo ela é exilada.
#[test]
fn magar_turns_a_spell_into_a_creature_that_casts_it() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let magar = scenario
        .add_creature_from_oracle(P0, "Magar of the Magic Strings", 3, 3, MAGAR)
        .id();
    let balm = scenario
        .add_spell_to_graveyard(P0, "Quiet Balm", false)
        .from_oracle_text("You gain 5 life.")
        .with_mana_cost(mana(9, vec![]))
        .id();
    let doom = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Doom", true, "Destroy target creature.")
        .id();
    let mut purse = colorless(1);
    purse.extend(pool(ManaType::Black, 1));
    purse.extend(pool(ManaType::Red, 1));
    scenario.with_mana_pool(P0, purse);
    let mut runner = scenario.build();
    assert!(activate(&mut runner, magar, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(balm)),
        _ => None,
    });
    let puppet = &runner.state().objects[&balm];
    assert_eq!(puppet.zone, Zone::Battlefield);
    assert!(puppet.face_down);
    assert_eq!((puppet.power, puppet.toughness), (Some(3), Some(3)));
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    to_attack(&mut runner, P0);
    attack(&mut runner, vec![(balm, AttackTarget::Player(P1))]);
    play_until(
        &mut runner,
        at(P0, Phase::PostCombatMain),
        |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => accept(),
            _ => None,
        },
    );
    assert_eq!([runner.life(P0), runner.life(P1)], [25, 17]);
    assert_eq!(zone(&runner, balm), Zone::Battlefield);
    cast_at(&mut runner, doom, &[TargetRef::Object(balm)]);
    assert_eq!(zone(&runner, balm), Zone::Exile);
}

// ---------------------------------------------------------------------------
// Panglacial Wurm
// ---------------------------------------------------------------------------

const WURM: &str =
    "Trample\nWhile you're searching your library, you may cast this card from your library.";

/// CR 601.3b + CR 608.2g: quem procura no próprio grimório pode conjurá-la no meio, e a procura
/// continua; recusar ou não ter mana não atrapalha.
#[test]
fn panglacial_wurm_is_cast_in_the_middle_of_a_search() {
    for (wants, floating, casts) in [(true, 7, true), (false, 7, false), (true, 3, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0]);
        let wurm = scenario
            .add_creature_to_library_top(P0, "Panglacial Wurm", 9, 5)
            .from_oracle_text_with_keywords(&["trample"], WURM)
            .with_mana_cost(mana(5, vec![ManaCostShard::Green, ManaCostShard::Green]))
            .id();
        let prize = scenario
            .add_creature_to_library_top(P0, "Quiet Prize", 1, 1)
            .id();
        let tutor = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Quiet Tutor",
                false,
                "Search your library for a card, put it into your hand, then shuffle.",
            )
            .id();
        scenario.with_mana_pool(P0, pool(ManaType::Green, floating));
        let mut runner = scenario.build();
        cast(&mut runner, tutor);
        let mut searched = false;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert!(!searched && *player == P0 && floating == 7);
                Some(GameAction::DecideOptionalEffect { accept: wants })
            }
            WaitingFor::SearchChoice { cards, .. } => {
                searched = true;
                assert_eq!(cards.contains(&wurm), !casts);
                Some(GameAction::SelectCards { cards: vec![prize] })
            }
            WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
            WaitingFor::CastOffer { .. } => Some(GameAction::GraveyardPaidCastChoice {
                choice: CastChoice::Cast,
            }),
            _ => None,
        });
        assert!(searched, "the search goes on");
        assert_eq!(zone(&runner, prize), Zone::Hand);
        assert_eq!(
            zone(&runner, wurm),
            if casts {
                Zone::Battlefield
            } else {
                Zone::Library
            }
        );
    }
}

// ---------------------------------------------------------------------------
// Ertai's Meddling
// ---------------------------------------------------------------------------

const MEDDLING: &str = "X can't be 0.\nTarget spell's controller exiles it with X delay counters on it.\nAt the beginning of each of that player's upkeeps, if that card is exiled, remove a delay counter from it. If the card has no delay counters on it, the player puts it onto the stack as a copy of the original spell.";

/// CR 707.10 + CR 608.2b: o feitiço fica exilado por X manutenções de quem o conjurou e volta à
/// pilha com os mesmos alvos, sem ser conjurado de novo.
#[test]
fn ertais_meddling_brings_the_spell_back_with_its_choices() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let meddling = scenario
        .add_spell_to_hand_from_oracle(P1, "Ertai's Meddling", true, MEDDLING)
        .with_mana_cost(mana(0, vec![ManaCostShard::X]))
        .id();
    let sting = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Quiet Sting",
            false,
            "Quiet Sting deals 3 damage to target player.",
        )
        .id();
    scenario.with_mana_pool(P1, colorless(2));
    let mut runner = scenario.build();
    cast(&mut runner, sting);
    runner
        .act(GameAction::ChooseTarget {
            target: Some(TargetRef::Player(P1)),
        })
        .expect("aims");
    play_until(
        &mut runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1),
        |_| None,
    );
    cast(&mut runner, meddling);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 2 }),
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(sting)),
        WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
        _ => None,
    });
    let delay = CounterType::Generic("delay".to_string());
    assert_eq!(zone(&runner, sting), Zone::Exile);
    assert_eq!(counters(&runner, sting, &delay), 2);
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    assert_eq!(
        counters(&runner, sting, &delay),
        2,
        "only its caster's upkeeps"
    );
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    assert_eq!(counters(&runner, sting, &delay), 1);
    assert_eq!(runner.life(P1), 20);
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    assert_eq!(runner.life(P1), 17);
    assert_eq!(zone(&runner, sting), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Cartas que falam de planos, com e sem um baralho de planos na mesa
// ---------------------------------------------------------------------------

/// Um plano virado para cima e outro no baralho de planos.
fn with_planes(mut scenario: GameScenario) -> (GameRunner, [ObjectId; 2]) {
    let db = crate::support::shared_card_db().expect("the card fixture is available");
    let planes = [(); 2].map(|()| scenario.add_real_card(P0, "Naya", Zone::Command, db));
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.planar_controller = Some(P0);
    state.format_config.format = GameFormat::Planechase;
    state.command_zone.retain(|id| *id != planes[1]);
    state.objects.get_mut(&planes[1]).expect("a card").face_down = true;
    state.planar_deck.push_back(planes[1]);
    assert_eq!(active_plane(runner.state()), Some(planes[0]));
    (runner, planes)
}

/// Resolve tudo e devolve o que aconteceu no caminho.
fn story(
    runner: &mut GameRunner,
    first: GameAction,
    mut answer: impl FnMut(&GameRunner) -> Option<GameAction>,
) -> Vec<GameEvent> {
    let mut events = runner.act(first).expect("legal").events;
    for _ in 0..60 {
        if quiet(runner) && runner.state().stack.is_empty() {
            return events;
        }
        let action = answer(runner).unwrap_or(GameAction::PassPriority);
        events.extend(runner.act(action).expect("legal").events);
    }
    panic!("never settled: {:?}", runner.state().waiting_for);
}

fn faces(events: &[GameEvent]) -> Vec<PlanarDieFace> {
    events
        .iter()
        .filter_map(|event| match event {
            GameEvent::PlanarDieRolled { face, .. } => Some(*face),
            _ => None,
        })
        .collect()
}

const TARDIS: &str = "Flying\nWhenever this Vehicle attacks, if you control a Time Lord, the next spell you cast this turn has cascade and you may planeswalk.\nCrew 2 (Tap any number of creatures you control with total power 2 or more: This Vehicle becomes an artifact creature until end of turn.)";

/// CR 603.4 + CR 702.85a + CR 701.31a: com um Senhor do Tempo, só a próxima mágica tem cascata; sem
/// planos a viagem não faz nada, e com planos o plano da mesa muda.
#[test]
fn tardis_gives_cascade_and_travels_only_with_planes() {
    for (time_lord, planes) in [(true, false), (true, true), (false, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let tardis = scenario
            .add_creature(P0, "TARDIS", 2, 4)
            .as_artifact_creature()
            .from_oracle_text(TARDIS)
            .id();
        let mut doctor = scenario.add_creature(P0, "Quiet Traveler", 1, 1);
        if time_lord {
            doctor.with_subtypes(vec!["Time Lord"]);
        }
        let spells = ["Quiet First", "Quiet Second"].map(|name| {
            scenario
                .add_spell_to_hand_from_oracle(P0, name, true, "You gain 1 life.")
                .with_mana_cost(mana(2, vec![]))
                .id()
        });
        let (mut runner, board) = if planes {
            let (runner, planes) = with_planes(scenario);
            (runner, Some(planes))
        } else {
            (scenario.build(), None)
        };
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(tardis, AttackTarget::Player(P1))]);
        let mut offered = false;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(*player, P0);
                offered = true;
                accept()
            }
            _ => None,
        });
        assert_eq!(offered, time_lord);
        if let Some([from, to]) = board {
            assert_eq!(active_plane(runner.state()), Some(to));
            assert_eq!(zone(&runner, from), Zone::Command);
        }
        let cascades = spells.map(|spell| {
            give(&mut runner, P0, colorless(2));
            let mut cascades = 0;
            let card_id = runner.state().objects[&spell].card_id;
            story(
                &mut runner,
                GameAction::CastSpell {
                    object_id: spell,
                    card_id,
                    targets: vec![],
                    payment_mode: CastPaymentMode::Auto,
                },
                |runner| match &runner.state().waiting_for {
                    WaitingFor::CastOffer { .. } => {
                        cascades += 1;
                        Some(GameAction::CascadeChoice {
                            choice: CastChoice::Decline,
                        })
                    }
                    _ => None,
                },
            );
            cascades
        });
        assert_eq!(cascades, [usize::from(time_lord), 0]);
        assert_eq!(runner.life(P0), 22);
    }
}

const MISSY: &str = "Whenever another nonartifact creature dies, return it to the battlefield under your control face down and tapped. It's a 2/2 Cyberman artifact creature.\nAt the beginning of your end step, each opponent faces a villainous choice — Each artifact creature you control deals 1 damage to that opponent, or you draw a card and chaos ensues.";

/// CR 701.55a + CR 311.7: cada oponente escolhe por si; sem planos o caos só não faz nada, e com um
/// plano na mesa a habilidade de caos dele dispara.
#[test]
fn missy_offers_chaos_even_without_planes() {
    for planes in [false, true] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let missy = scenario
            .add_creature_from_oracle(P0, "Missy", 4, 5, MISSY)
            .with_color(vec![ManaColor::Red])
            .id();
        scenario
            .add_creature(P0, "Quiet Elk", 1, 1)
            .with_color(vec![ManaColor::Green]);
        let prey = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
        let bolt = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet End", true, "Destroy target creature.")
            .id();
        let mut runner = if planes {
            with_planes(scenario).0
        } else {
            scenario.build()
        };
        cast_at(&mut runner, bolt, &[TargetRef::Object(prey)]);
        evaluate_layers(runner.state_mut());
        let back = &runner.state().objects[&prey];
        assert!(back.face_down && back.tapped && back.controller == P0);
        assert_eq!((back.power, back.toughness), (Some(2), Some(2)));
        assert!(back.card_types.subtypes.iter().any(|t| t == "Cyberman"));
        let hand = runner.state().players[0].hand.len();
        let mut choosers = vec![];
        let mut chaos = 0;
        play_until(&mut runner, at(P1, Phase::Upkeep), |runner| {
            match &runner.state().waiting_for {
                WaitingFor::ChooseOneOfBranch { player, .. } => {
                    choosers.push(*player);
                    Some(GameAction::ChooseBranch {
                        index: usize::from(*player == P2),
                    })
                }
                WaitingFor::TriggerTargetSelection { .. } => {
                    chaos += 1;
                    aim(TargetRef::Object(missy))
                }
                _ => None,
            }
        });
        assert_eq!(choosers, [P1, P2]);
        assert_eq!([P0, P1, P2].map(|player| runner.life(player)), [20, 19, 20]);
        assert_eq!(runner.state().players[0].hand.len(), hand + 1);
        assert_eq!(chaos, usize::from(planes));
    }
}

const POWERSTONE: &str = "{T}: Add {C}.\n{T}: Roll the planar die. Activate only as a sorcery.";
const ELIXIR: &str = "If you would roll one or more planar dice, instead roll that many planar dice plus one and ignore one.\n{T}: Add {C}{C}.";

/// CR 901.3a + CR 901.9b + CR 901.8: o dado do artefato vale o mesmo que o da mesa, não encarece a
/// próxima rolagem paga, e sem planos não trava nem muda nada.
#[test]
fn fractured_powerstone_rolls_the_planar_die() {
    let mut seen = std::collections::HashSet::new();
    for seed in 0..40 {
        for planes in [false, true] {
            let mut scenario = GameScenario::new_n_player(3, seed);
            scenario.at_phase(Phase::PreCombatMain);
            libraries(&mut scenario, &[P0]);
            let stone = scenario
                .add_artifact_from_oracle(P0, "Fractured Powerstone", POWERSTONE)
                .id();
            let [green, _] = ["Quiet Elk", "Quiet Ox"].map(|name| {
                scenario
                    .add_creature(P0, name, 1, 1)
                    .with_color(vec![ManaColor::Green])
                    .id()
            });
            let (mut runner, board) = if planes {
                let (runner, planes) = with_planes(scenario);
                (runner, Some(planes))
            } else {
                (scenario.build(), None)
            };
            let mut chaos = false;
            let events = story(
                &mut runner,
                GameAction::ActivateAbility {
                    source_id: stone,
                    ability_index: 1,
                    payment_mode: CastPaymentMode::Auto,
                },
                |runner| match &runner.state().waiting_for {
                    WaitingFor::TriggerTargetSelection { .. } => {
                        chaos = true;
                        aim(TargetRef::Object(green))
                    }
                    _ => None,
                },
            );
            let [face] = faces(&events)[..] else {
                panic!("one die")
            };
            assert!(runner.state().objects[&stone].tapped);
            assert!(runner.state().planar_die_actions_this_turn.is_empty());
            if let Some([from, to]) = board {
                seen.insert(format!("{face:?}"));
                assert_eq!(chaos, face == PlanarDieFace::Chaos);
                let here = if face == PlanarDieFace::Planeswalk {
                    to
                } else {
                    from
                };
                assert_eq!(active_plane(runner.state()), Some(here));
            } else {
                assert!(!chaos);
            }
        }
    }
    assert_eq!(seen.len(), 3);
}

/// CR 706.6: rola dois dados, quem rola escolhe o que vale, e o ignorado nunca aconteceu. Faces
/// iguais, ou uma mesa sem planos, não perguntam nada; o dado do oponente continua um só.
#[test]
fn ichor_elixir_keeps_one_of_two_planar_dice() {
    let mut asked = 0;
    for seed in 0..30 {
        for (planes, roller, paid) in [
            (true, P0, false),
            (true, P0, true),
            (true, P1, false),
            (false, P0, false),
        ] {
            let mut scenario = GameScenario::new_n_player(3, seed);
            scenario.at_phase(Phase::PreCombatMain);
            libraries(&mut scenario, &[P0]);
            let stone = scenario
                .add_artifact_from_oracle(P0, "Fractured Powerstone", "{0}: Roll the planar die.")
                .id();
            let elixir = if roller == P0 { P0 } else { P1 };
            scenario.add_artifact_from_oracle(elixir, "Ichor Elixir", ELIXIR);
            let green = scenario
                .add_creature(P0, "Quiet Elk", 1, 1)
                .with_color(vec![ManaColor::Green])
                .id();
            let mut runner = if planes {
                with_planes(scenario).0
            } else {
                scenario.build()
            };
            let first = if paid {
                GameAction::RollPlanarDie
            } else {
                GameAction::ActivateAbility {
                    source_id: stone,
                    ability_index: 0,
                    payment_mode: CastPaymentMode::Auto,
                }
            };
            let mut choices = 0;
            let events = story(&mut runner, first, |runner| {
                match &runner.state().waiting_for {
                    WaitingFor::ChooseOneOfBranch {
                        player, branches, ..
                    } => {
                        assert_eq!((*player, branches.len()), (P0, 2));
                        choices += 1;
                        Some(GameAction::ChooseBranch { index: 1 })
                    }
                    WaitingFor::TriggerTargetSelection { .. } => aim(TargetRef::Object(green)),
                    _ => None,
                }
            });
            assert_eq!(faces(&events).len(), 1, "the ignored die never happened");
            assert!(choices <= usize::from(planes && roller == P0));
            asked += choices;
        }
    }
    assert!(asked > 10, "different faces are a choice: {asked}");
}

const BELEREN: &str = "Space sculptor (Space Beleren divides the battlefield into alpha, beta, and gamma sectors. If a creature isn't assigned to a sector, its controller assigns it to one. Opponents assign first.)\n[+1]: Creatures in each sector can be blocked this turn only by creatures in the same sector.\n[−1]: Put a +1/+1 counter on each creature in the sector of your choice.\n[−5]: Destroy all creatures in the sector of your choice.";

/// O setor de cada criatura, escolhido por quem a controla: os oponentes antes, na ordem do turno.
fn to_sectors(runner: &mut GameRunner, plan: &[(ObjectId, PlayerId, Sector)]) {
    for (creature, chooser, sector) in plan {
        let WaitingFor::NamedChoice {
            player,
            options,
            decision_subject_id,
            ..
        } = &runner.state().waiting_for
        else {
            panic!("expected a sector: {:?}", runner.state().waiting_for)
        };
        assert_eq!((*player, *decision_subject_id), (*chooser, Some(*creature)));
        assert_eq!(options.len(), 3);
        runner
            .act(GameAction::ChooseOption {
                choice: sector.name().to_string(),
            })
            .expect("assigns");
        assert_eq!(runner.state().objects[creature].sector, Some(*sector));
    }
    assert!(quiet(runner), "{:?}", runner.state().waiting_for);
}

struct Sectors {
    runner: GameRunner,
    beleren: ObjectId,
    mine: [ObjectId; 2],
    theirs: [ObjectId; 2],
    third: ObjectId,
}

fn sectors(loyalty: u32) -> Sectors {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let beleren = scenario
        .add_planeswalker_from_oracle(P0, "Space Beleren", "Jace", loyalty, BELEREN)
        .id();
    let mine = ["Quiet Elk", "Quiet Owl"].map(|name| scenario.add_creature(P0, name, 2, 2).id());
    let theirs = ["Quiet Bear", "Quiet Ox"].map(|name| scenario.add_creature(P1, name, 2, 2).id());
    let third = scenario.add_creature(P2, "Quiet Fox", 2, 2).id();
    let mut runner = scenario.build();
    runner.act(GameAction::PassPriority).expect("passes");
    to_sectors(
        &mut runner,
        &[
            (theirs[0], P1, Sector::Alpha),
            (theirs[1], P1, Sector::Beta),
            (third, P2, Sector::Gamma),
            (mine[0], P0, Sector::Alpha),
            (mine[1], P0, Sector::Gamma),
        ],
    );
    Sectors {
        runner,
        beleren,
        mine,
        theirs,
        third,
    }
}

/// CR 702.158c-e + CR 509.1b: cada atacante só é bloqueado por quem está no setor dele, e os setores
/// aparecem na mesa como marca da criatura.
#[test]
fn space_beleren_splits_the_blockers_by_sector() {
    let Sectors {
        mut runner,
        beleren,
        mine,
        theirs,
        ..
    } = sectors(3);
    let badges = engine::game::derived_views::derive_views(runner.state(), Some(P1))
        .battlefield_keyword_badges;
    assert!(badges[&mine[0]].contains(&Keyword::Unknown("Alpha sector".into())));
    while runner.state().priority_player != P0 {
        runner.act(GameAction::PassPriority).expect("passes");
    }
    assert!(activate(&mut runner, beleren, 0));
    settle(&mut runner, |_| None);
    to_attack(&mut runner, P0);
    attack(
        &mut runner,
        mine.map(|id| (id, AttackTarget::Player(P1))).to_vec(),
    );
    play_until(
        &mut runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::DeclareBlockers { player, .. } if player == P1),
        |_| None,
    );
    for (blocker, attacker) in [
        (theirs[0], mine[1]),
        (theirs[1], mine[0]),
        (theirs[1], mine[1]),
    ] {
        assert!(runner
            .act(GameAction::DeclareBlockers {
                assignments: vec![(blocker, attacker)],
            })
            .is_err());
    }
    runner
        .act(GameAction::DeclareBlockers {
            assignments: vec![(theirs[0], mine[0])],
        })
        .expect("the same sector blocks");
}

/// CR 702.158b-d: o -1 e o -5 pedem o setor e agem em todos dele; quem entra depois ganha setor ao
/// entrar; sem a Space Beleren, as marcas somem.
#[test]
fn space_beleren_acts_on_the_chosen_sector() {
    for (ability, loyalty) in [(1, 3), (2, 5)] {
        let Sectors {
            mut runner,
            beleren,
            mine,
            theirs,
            third,
        } = sectors(loyalty);
        while runner.state().priority_player != P0 {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        assert!(activate(&mut runner, beleren, ability));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseOneOfBranch {
                player, branches, ..
            } => {
                assert_eq!((*player, branches.len()), (P0, 3));
                Some(GameAction::ChooseBranch { index: 2 })
            }
            _ => None,
        });
        let inside = [mine[1], third];
        let outside = [mine[0], theirs[0], theirs[1]];
        for id in outside {
            assert_eq!(zone(&runner, id), Zone::Battlefield);
            assert_eq!(counters(&runner, id, &CounterType::Plus1Plus1), 0);
        }
        for id in inside {
            if ability == 1 {
                assert_eq!(counters(&runner, id, &CounterType::Plus1Plus1), 1);
            } else {
                assert_eq!(zone(&runner, id), Zone::Graveyard);
            }
        }
        let gone = ability == 2;
        assert_eq!(zone(&runner, beleren) == Zone::Graveyard, gone);
        assert_eq!(runner.state().objects[&mine[0]].sector.is_none(), gone);
        let late = {
            let state = runner.state_mut();
            let id = engine::game::zones::create_object(
                state,
                engine::types::identifiers::CardId(900),
                P0,
                "Quiet Late".to_string(),
                Zone::Hand,
            );
            let object = state.objects.get_mut(&id).expect("a card");
            object.card_types.core_types = vec![engine::types::card_type::CoreType::Creature];
            object.base_card_types = object.card_types.clone();
            object.base_power = Some(1);
            object.base_toughness = Some(1);
            object.power = Some(1);
            object.toughness = Some(1);
            id
        };
        cast(&mut runner, late);
        let mut asked = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { player, .. } => {
                assert_eq!(*player, P0);
                asked += 1;
                Some(GameAction::ChooseOption {
                    choice: "Beta sector".into(),
                })
            }
            _ => None,
        });
        assert_eq!(asked, usize::from(!gone));
        assert_eq!(
            runner.state().objects[&late].sector,
            (!gone).then_some(Sector::Beta)
        );
    }
}
