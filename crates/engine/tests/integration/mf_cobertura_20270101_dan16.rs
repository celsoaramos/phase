//! Cobertura de cartas, 01/01/2027: custos de atacar e de bloquear que não são mana, ataques com
//! pressa só contra alguns, feitiços exilados em vez de anulados e buscas fora do jogo.

use engine::game::combat::AttackTarget;
use engine::game::deck_loading::DeckEntry;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::turn_control::authorized_submitter_for_player;
use engine::types::ability::TargetRef;
use engine::types::actions::{CastChoice, GameAction, OutsideGameSelection};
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
// Guile
// ---------------------------------------------------------------------------

const GUILE: &str = "This creature can't be blocked except by three or more creatures.\nIf a spell or ability you control would counter a spell, instead exile that spell and you may play that card without paying its mana cost.\nWhen Guile is put into a graveyard from anywhere, shuffle it into its owner's library.";

/// CR 614.1a + CR 614.6 + CR 608.2g: o feitiço é exilado em vez de anulado e você pode conjurá-lo de
/// graça na hora; recusado, fica exilado. Um anulador de outro jogador segue anulando.
#[test]
fn guile_steals_the_spell_it_would_counter() {
    for (owner_of_counter, takes) in [(P0, true), (P0, false), (P2, true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario
            .add_creature(P0, "Guile", 6, 6)
            .from_oracle_text(GUILE);
        let prize = scenario
            .add_spell_to_hand_from_oracle(P1, "Quiet Gift", true, "You gain 5 life.")
            .with_mana_cost(mana(3, vec![]))
            .id();
        let counter = scenario
            .add_spell_to_hand_from_oracle(
                owner_of_counter,
                "Quiet Denial",
                true,
                "Counter target spell. You gain 1 life.",
            )
            .id();
        scenario.with_mana_pool(P1, colorless(3));
        let mut runner = scenario.build();
        while runner.state().priority_player != P1 {
            runner.act(GameAction::PassPriority).expect("passes");
        }
        cast(&mut runner, prize);
        while runner.state().priority_player != owner_of_counter {
            runner.act(GameAction::PassPriority).expect("passes");
            assert_eq!(
                runner.state().stack.len(),
                1,
                "{:?}",
                runner.state().priority_player
            );
        }
        cast(&mut runner, counter);
        let mut offered = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(prize)),
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(*player, P0);
                offered += 1;
                Some(GameAction::DecideOptionalEffect { accept: takes })
            }
            _ => None,
        });
        let guiled = owner_of_counter == P0;
        assert_eq!(offered, usize::from(guiled));
        assert_eq!(
            [P0, P1, P2].map(|player| runner.life(player)),
            match (guiled, takes) {
                (true, true) => [26, 20, 20],
                (true, false) => [21, 20, 20],
                _ => [20, 20, 21],
            }
        );
        let end = if guiled && !takes {
            Zone::Exile
        } else {
            Zone::Graveyard
        };
        assert_eq!(zone(&runner, prize), end);
    }
}

// ---------------------------------------------------------------------------
// Frenzied Saddlebrute
// ---------------------------------------------------------------------------

const SADDLEBRUTE: &str = "Haste\nAll creatures can attack your opponents and planeswalkers your opponents control as though those creatures had haste.";

/// CR 302.6 + CR 702.10b: a criatura recém-chegada de qualquer jogador ataca os oponentes de quem
/// controla a Saddlebrute, e não quem a controla.
#[test]
fn frenzied_saddlebrute_hastens_attacks_on_your_opponents_only() {
    for brute in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        if brute {
            scenario
                .add_creature(P1, "Frenzied Saddlebrute", 5, 4)
                .from_oracle_text_with_keywords(&["haste"], SADDLEBRUTE);
        }
        let fresh = scenario
            .add_creature(P0, "Quiet Recruit", 2, 2)
            .with_summoning_sickness()
            .id();
        let veteran = scenario.add_creature(P0, "Quiet Elk", 2, 2).id();
        let mut runner = scenario.build();
        to_attack(&mut runner, P0);
        for (attacker, target, legal) in
            [(fresh, P1, false), (fresh, P2, brute), (veteran, P1, true)]
        {
            let mut probe = GameRunner::from_state(runner.state().clone());
            let result = probe.act(GameAction::DeclareAttackers {
                attacks: vec![(attacker, AttackTarget::Player(target))],
                bands: vec![],
            });
            assert_eq!(result.is_ok(), legal, "{attacker:?} at {target:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// Custos de atacar e de bloquear que não são mana
// ---------------------------------------------------------------------------

const SIVITRI: &str = "[+1]: Until your next turn, creatures can't attack you or planeswalkers you control unless their controller pays 2 life for each of those creatures.\n[−3]: Search your library for a Dragon card, reveal it, put it into your hand, then shuffle.\n[−7]: Destroy all non-Dragon creatures.\nSivitri, Dragon Master can be your commander.";

/// CR 508.1h + CR 119.4: 2 de vida por criatura que ataca você ou a Sivitri, nada por quem ataca
/// outro jogador, e quem recusa volta a declarar. Passado o seu próximo turno, acabou.
#[test]
fn sivitri_asks_life_for_each_attacker() {
    for pays in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let sivitri = scenario
            .add_planeswalker_from_oracle(P0, "Sivitri, Dragon Master", "Sivitri", 4, SIVITRI)
            .id();
        let raiders = ["Quiet Elk", "Quiet Ox", "Quiet Fox"]
            .map(|name| scenario.add_creature(P1, name, 1, 1).id());
        let mut runner = scenario.build();
        assert!(activate(&mut runner, sivitri, 0));
        settle(&mut runner, |_| None);
        to_attack(&mut runner, P1);
        attack(
            &mut runner,
            vec![
                (raiders[0], AttackTarget::Player(P0)),
                (raiders[1], AttackTarget::Planeswalker(sivitri)),
                (raiders[2], AttackTarget::Player(P2)),
            ],
        );
        let WaitingFor::CombatTaxPayment { player, life, .. } = &runner.state().waiting_for else {
            panic!("expected the cost: {:?}", runner.state().waiting_for)
        };
        assert_eq!((*player, *life), (P1, 4));
        runner
            .act(GameAction::PayCombatTax { accept: pays })
            .expect("answers");
        assert_eq!(runner.life(P1), if pays { 16 } else { 20 });
        if pays {
            assert_eq!(
                runner.state().combat.as_ref().map(|c| c.attackers.len()),
                Some(3)
            );
            play_until(&mut runner, at(P2, Phase::Upkeep), |_| None);
            assert_eq!([P0, P2].map(|player| runner.life(player)), [19, 19]);
            assert_eq!(counters(&runner, sivitri, &CounterType::Loyalty), 4);
            to_attack(&mut runner, P1);
            attack(&mut runner, vec![(raiders[0], AttackTarget::Player(P0))]);
            assert_eq!(runner.life(P1), 16, "her next turn has come");
        } else {
            assert!(matches!(
                runner.state().waiting_for,
                WaitingFor::DeclareAttackers { .. }
            ));
        }
    }
}

const WOODLANDS: &str = "Green creatures can't attack unless their controller sacrifices a land of their choice for each green creature they control that's attacking. (This cost is paid as attackers are declared.)";

/// CR 508.1h-j: um terreno de quem ataca por criatura verde, pago junto com a declaração; sem
/// terreno a criatura nem pode atacar, e as de outra cor não pagam nada.
#[test]
fn flooded_woodlands_costs_a_land_for_each_green_attacker() {
    for lands in [2, 1, 0] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_enchantment_from_oracle(P1, "Flooded Woodlands", WOODLANDS);
        scenario.add_basic_land(P1, ManaColor::Green);
        let green = ["Quiet Elk", "Quiet Ox"].map(|name| {
            scenario
                .add_creature(P0, name, 2, 2)
                .with_color(vec![ManaColor::Green])
                .id()
        });
        let red = scenario
            .add_creature(P0, "Quiet Hound", 2, 2)
            .with_color(vec![ManaColor::Red])
            .id();
        let fields: Vec<ObjectId> = (0..lands)
            .map(|_| scenario.add_basic_land(P0, ManaColor::Green))
            .collect();
        let mut runner = scenario.build();
        to_attack(&mut runner, P0);
        let all = |ids: &[ObjectId]| {
            ids.iter()
                .map(|id| (*id, AttackTarget::Player(P1)))
                .collect::<Vec<_>>()
        };
        let both = GameRunner::from_state(runner.state().clone())
            .act(GameAction::DeclareAttackers {
                attacks: all(&[green[0], green[1], red]),
                bands: vec![],
            })
            .is_ok();
        assert_eq!(both, lands == 2);
        if lands == 0 {
            attack(&mut runner, all(&[red]));
            assert!(quiet(&runner), "{:?}", runner.state().waiting_for);
            continue;
        }
        attack(&mut runner, all(&green[..lands]));
        for field in &fields {
            let WaitingFor::PayCost {
                player, choices, ..
            } = &runner.state().waiting_for
            else {
                panic!("expected a land: {:?}", runner.state().waiting_for)
            };
            assert!(*player == P0 && choices.contains(field));
            assert_eq!(zone(&runner, *field), Zone::Battlefield, "paid together");
            runner
                .act(GameAction::SelectCards {
                    cards: vec![*field],
                })
                .expect("pays");
        }
        for field in &fields {
            assert_eq!(zone(&runner, *field), Zone::Graveyard);
        }
        assert_eq!(
            runner.state().combat.as_ref().map(|c| c.attackers.len()),
            Some(lands)
        );
    }
}

const HEAT_WAVE: &str = "Cumulative upkeep {R} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nBlue creatures can't block creatures you control.\nNonblue creatures can't block creatures you control unless their controller pays 1 life for each blocking creature they control.";

/// CR 509.1b-f: as azuis não bloqueiam, as outras custam 1 de vida cada; quem bloqueia criatura de
/// outro jogador não paga.
#[test]
fn heat_wave_asks_life_for_each_blocker() {
    for (holder, cost) in [(P0, 2), (P2, 0)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_enchantment_from_oracle(holder, "Heat Wave", HEAT_WAVE);
        let raider = scenario.add_creature(P0, "Quiet Giant", 9, 9).id();
        let blockers =
            ["Quiet Elk", "Quiet Ox"].map(|name| scenario.add_creature(P1, name, 1, 1).id());
        let blue = scenario
            .add_creature(P1, "Quiet Eel", 1, 1)
            .with_color(vec![ManaColor::Blue])
            .id();
        let mut runner = scenario.build();
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(raider, AttackTarget::Player(P1))]);
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::DeclareBlockers { player, .. } if player == P1),
            |_| None,
        );
        let drowned = GameRunner::from_state(runner.state().clone())
            .act(GameAction::DeclareBlockers {
                assignments: vec![(blue, raider)],
            })
            .is_ok();
        assert_eq!(drowned, holder == P2);
        runner
            .act(GameAction::DeclareBlockers {
                assignments: blockers.map(|blocker| (blocker, raider)).to_vec(),
            })
            .expect("declares");
        if cost > 0 {
            assert!(matches!(
                runner.state().waiting_for,
                WaitingFor::CombatTaxPayment {
                    player: P1,
                    life: 2,
                    ..
                }
            ));
            runner
                .act(GameAction::PayCombatTax { accept: true })
                .expect("pays");
        }
        assert_eq!(runner.life(P1), 20 - cost);
        let combat = runner.state().combat.as_ref().expect("in combat");
        assert_eq!(combat.blocker_to_attacker.len(), 2);
    }
}

const HOLLOW: &str = "This creature can't attack or block unless you tap an untapped creature you control not declared as an attacking or blocking creature this combat. (This cost is paid as attackers or blockers are declared.)";

/// CR 508.1h + CR 509.1d: vira outra criatura que não está no combate, tanto para atacar quanto para
/// bloquear; sozinha não faz nenhum dos dois.
#[test]
fn hollow_warrior_taps_a_creature_to_attack_or_block() {
    for (owner, helper) in [(P0, true), (P0, false), (P1, true), (P1, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let warrior = scenario
            .add_creature(owner, "Hollow Warrior", 4, 4)
            .from_oracle_text(HOLLOW)
            .id();
        let friend = helper.then(|| scenario.add_creature(owner, "Quiet Squire", 1, 1).id());
        let raider = scenario.add_creature(P0, "Quiet Giant", 9, 9).id();
        let mut runner = scenario.build();
        to_attack(&mut runner, P0);
        let declaration = if owner == P0 {
            GameAction::DeclareAttackers {
                attacks: vec![
                    (warrior, AttackTarget::Player(P1)),
                    (raider, AttackTarget::Player(P1)),
                ],
                bands: vec![],
            }
        } else {
            attack(&mut runner, vec![(raider, AttackTarget::Player(P1))]);
            play_until(
                &mut runner,
                |runner| {
                    matches!(runner.state().waiting_for, WaitingFor::DeclareBlockers { player, .. } if player == P1)
                        || runner.life(P1) < 20
                },
                |_| None,
            );
            GameAction::DeclareBlockers {
                assignments: vec![(warrior, raider)],
            }
        };
        let declared = runner.act(declaration).is_ok();
        assert_eq!(declared, helper);
        let Some(friend) = friend else { continue };
        let WaitingFor::PayCost {
            player, choices, ..
        } = &runner.state().waiting_for
        else {
            panic!("expected a creature: {:?}", runner.state().waiting_for)
        };
        assert_eq!((*player, choices.as_slice()), (owner, &[friend][..]));
        runner
            .act(GameAction::SelectCards {
                cards: vec![friend],
            })
            .expect("taps");
        assert!(runner.state().objects[&friend].tapped);
        let combat = runner.state().combat.as_ref().expect("in combat");
        if owner == P0 {
            assert_eq!(combat.attackers.len(), 2);
        } else {
            assert!(combat.blocker_to_attacker.contains_key(&warrior));
        }
    }
}

// ---------------------------------------------------------------------------
// Buscas que alcançam fora do jogo
// ---------------------------------------------------------------------------

const INVASION: &str = "When this enchantment enters, search your library, graveyard, and/or outside the game for an instant or sorcery card you own, reveal it, and put it into your hand. If you search your library this way, shuffle.";

/// CR 701.23a + CR 903.11: sem reserva, como no Commander, sobram grimório e cemitério; com reserva
/// aparece a opção de fora do jogo, e a carta de lá vem para a mão.
#[test]
fn invasion_of_arcavios_searches_wherever_there_is_a_card() {
    for (place, sideboard) in [(0, false), (1, false), (2, true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0]);
        let shelved = scenario
            .add_spell_to_library_top(P0, "Quiet Page", true)
            .id();
        let buried = scenario.add_spell_to_graveyard(P0, "Quiet Ash", true).id();
        let invasion = scenario
            .add_enchantment_to_hand_from_oracle(P0, "Invasion of Arcavios", INVASION)
            .id();
        let mut runner = scenario.build();
        if sideboard {
            runner.state_mut().deck_pools = vec![PlayerDeckPool {
                player: P0,
                current_sideboard: std::sync::Arc::new(vec![DeckEntry {
                    card: CardFace {
                        name: "Quiet Wish".to_string(),
                        card_type: CardType {
                            core_types: vec![CoreType::Sorcery],
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                    count: 1,
                }]),
                ..Default::default()
            }];
        }
        cast(&mut runner, invasion);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseOneOfBranch { branches, .. } => {
                assert_eq!(branches.len(), if sideboard { 3 } else { 2 });
                Some(GameAction::ChooseBranch { index: place })
            }
            WaitingFor::SearchChoice { cards, .. } => {
                assert!(cards.contains(&buried));
                assert_eq!(cards.contains(&shelved), place == 0);
                Some(GameAction::SelectCards {
                    cards: vec![if place == 0 { shelved } else { buried }],
                })
            }
            WaitingFor::OutsideGameChoice { choices, .. } => {
                assert_eq!(choices.len(), 1);
                Some(GameAction::ChooseOutsideGameCards {
                    selections: vec![OutsideGameSelection::Sideboard { sideboard_index: 0 }],
                })
            }
            _ => None,
        });
        assert_eq!(
            names(&runner, P0, Zone::Hand),
            [["Quiet Page", "Quiet Ash", "Quiet Wish"][place]]
        );
    }
}

const TURTLES: &str = "Search your library and/or outside the game for exactly four legendary creature cards you own with different names, then reveal those cards. An opponent chooses two of them. Put the chosen cards into your hand and shuffle the rest into your library.";

/// CR 701.23a + CR 608.2d: quatro nomes, o oponente separa duas para a mão e as outras ficam no
/// grimório.
#[test]
fn turtles_forever_lets_an_opponent_halve_the_four() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0]);
    let turtles = ["Quiet Blue", "Quiet Red", "Quiet Purple", "Quiet Orange"].map(|name| {
        scenario
            .add_creature_to_library_top(P0, name, 2, 2)
            .as_legendary()
            .id()
    });
    let forever = scenario
        .add_spell_to_hand_from_oracle(P0, "Turtles Forever", true, TURTLES)
        .id();
    let mut runner = scenario.build();
    let size = runner.state().players[0].library.len();
    cast(&mut runner, forever);
    let mut picker = None;
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::SearchChoice { player, .. } => {
            assert_eq!(*player, P0);
            Some(GameAction::SelectCards {
                cards: turtles.to_vec(),
            })
        }
        WaitingFor::ChooseFromZoneChoice {
            player,
            cards,
            count,
            ..
        } => {
            assert_eq!((cards.len(), *count), (4, 2));
            picker = Some(*player);
            Some(GameAction::SelectCards {
                cards: vec![turtles[1], turtles[3]],
            })
        }
        WaitingFor::ChooseFromZoneOpponentChooser { player, .. } => {
            assert_eq!(*player, P0, "you say which opponent");
            Some(GameAction::ChooseZoneOpponentChooser { opponent: P2 })
        }
        _ => None,
    });
    assert_eq!(picker, Some(P2));
    assert_eq!(
        names(&runner, P0, Zone::Hand),
        ["Quiet Orange", "Quiet Red"]
    );
    assert_eq!(runner.state().players[0].library.len(), size - 2);
}

const HOLODECK: &str = "Once during each of your turns, you may play a permanent card you own from outside the game or from your graveyard.";

/// CR 601.3b: uma permanente do cemitério por turno seu, terreno ou feitiço, e não uma mágica.
#[test]
fn holodeck_plays_one_permanent_from_the_graveyard_each_turn() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_artifact_from_oracle(P0, "The Holodeck", HOLODECK);
    let bears = ["Quiet Bear", "Quiet Elk"].map(|name| {
        scenario
            .add_creature_to_graveyard(P0, name, 2, 2)
            .with_mana_cost(mana(1, vec![]))
            .id()
    });
    let page = scenario
        .add_spell_to_graveyard(P0, "Quiet Page", true)
        .with_mana_cost(mana(1, vec![]))
        .id();
    scenario.with_mana_pool(P0, colorless(3));
    let mut runner = scenario.build();
    let plays = |runner: &mut GameRunner, card: ObjectId| {
        let card_id = runner.state().objects[&card].card_id;
        let played = runner
            .act(GameAction::CastSpell {
                object_id: card,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_ok();
        settle(runner, |_| None);
        played
    };
    assert!(!plays(&mut runner, page));
    assert!(plays(&mut runner, bears[0]));
    assert!(!plays(&mut runner, bears[1]));
    assert_eq!(zone(&runner, bears[0]), Zone::Battlefield);
    play_until(&mut runner, at(P0, Phase::Upkeep), |_| None);
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    give(&mut runner, P0, colorless(1));
    assert!(plays(&mut runner, bears[1]), "a new turn");
}

// ---------------------------------------------------------------------------
// Word of Command
// ---------------------------------------------------------------------------

const COMMAND: &str = "Look at target opponent's hand and choose a card from it. You control that player until Word of Command finishes resolving. The player plays that card if able. While doing so, the player can activate mana abilities only if they're from lands that player controls and only if mana they produce is spent to activate other mana abilities of lands the player controls and/or to play that card. If the chosen card is cast as a spell, you control the player while that spell is resolving.";

/// CR 723.2 + CR 723.5: o oponente conjura a carta escolhida com a mana dele e quem decide tudo, até
/// ela resolver, é você. Sem mana, ou se for terreno fora do turno dele, nada acontece; no turno
/// dele o terreno entra.
#[test]
fn word_of_command_plays_the_opponents_card_for_them() {
    for (land, pick, their_turn) in [
        (true, 0, false),
        (false, 0, false),
        (true, 1, false),
        (false, 1, true),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let command = scenario
            .add_spell_to_hand_from_oracle(P0, "Word of Command", true, COMMAND)
            .id();
        let blaze = scenario
            .add_spell_to_hand_from_oracle(
                P1,
                "Quiet Blaze",
                false,
                "Quiet Blaze deals 3 damage to target player. Then that player may gain 1 life.",
            )
            .with_mana_cost(mana(0, vec![ManaCostShard::Red]))
            .id();
        let grove = scenario.add_land_to_hand(P1, "Quiet Grove").id();
        let mountain = land.then(|| scenario.add_basic_land(P1, ManaColor::Red));
        // Só terrenos podem pagar.
        let ember = scenario
            .add_artifact_from_oracle(P1, "Quiet Ember", "{T}: Add {R}.")
            .id();
        let mut runner = scenario.build();
        let card = [blaze, grove][pick];
        let happens = land && pick == 0;
        if their_turn {
            play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
            while runner.state().priority_player != P0 {
                runner.act(GameAction::PassPriority).expect("passes");
            }
        }
        let commands = |runner: &GameRunner| authorized_submitter_for_player(runner.state(), P1);
        cast(&mut runner, command);
        let (mut aimed, mut gained) = (false, false);
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().stack.is_empty(),
            |runner| match &runner.state().waiting_for {
                WaitingFor::TargetSelection { player, .. } if *player == P0 => {
                    aim(TargetRef::Player(P1))
                }
                WaitingFor::RevealChoice { player, cards, .. } => {
                    assert_eq!(*player, P0);
                    assert!(cards.contains(&blaze) && cards.contains(&grove));
                    Some(GameAction::SelectCards { cards: vec![card] })
                }
                WaitingFor::TargetSelection { player, .. } => {
                    assert_eq!((*player, commands(runner)), (P1, P0));
                    aimed = true;
                    aim(TargetRef::Player(P1))
                }
                WaitingFor::ManaPayment { player, .. } => {
                    assert_eq!((*player, commands(runner)), (P1, P0));
                    Some(GameAction::PassPriority)
                }
                WaitingFor::CastOffer { player, .. } => {
                    assert_eq!((*player, commands(runner), happens), (P1, P0, true));
                    Some(GameAction::GraveyardPaidCastChoice {
                        choice: CastChoice::Cast,
                    })
                }
                WaitingFor::OptionalEffectChoice { player, .. } => {
                    assert_eq!((*player, commands(runner)), (P1, P0));
                    gained = true;
                    Some(GameAction::DecideOptionalEffect { accept: false })
                }
                _ => None,
            },
        );
        assert_eq!(commands(&runner), P1, "the control is over");
        assert_eq!((aimed, gained), (happens, happens));
        assert_eq!(runner.life(P1), if happens { 17 } else { 20 });
        assert_eq!(
            zone(&runner, card),
            match (happens, their_turn) {
                (true, _) => Zone::Graveyard,
                (_, true) => Zone::Battlefield,
                _ => Zone::Hand,
            }
        );
        assert!(!runner.state().objects[&ember].tapped);
        if let Some(mountain) = mountain {
            assert_eq!(runner.state().objects[&mountain].tapped, happens);
        }
    }
}

// ---------------------------------------------------------------------------
// Illusionary Mask
// ---------------------------------------------------------------------------

const MASK: &str = "{X}: You may choose a creature card in your hand whose mana cost could be paid by some amount of, or all of, the mana you spent on {X}. If you do, you may cast that card face down as a 2/2 creature spell without paying its mana cost. If the creature that spell becomes as it resolves has not been turned face up and would assign or deal damage, be dealt damage, or become tapped, instead it's turned face up and assigns or deals damage, is dealt damage, or becomes tapped. Activate only as a sorcery.";

/// CR 708.4 + CR 614.1a: só as criaturas que a mana gasta pagaria podem ser escolhidas; a carta entra
/// virada para baixo como 2/2 e se revela antes de virar, de causar ou de receber dano.
#[test]
fn illusionary_mask_hides_a_creature_until_it_fights() {
    for unmasking in ["attack", "burn", "block"] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let mask = scenario
            .add_artifact_from_oracle(P0, "Illusionary Mask", MASK)
            .id();
        let drake = scenario
            .add_creature_to_hand(P0, "Quiet Drake", 5, 5)
            .with_mana_cost(mana(1, vec![ManaCostShard::Green]))
            .id();
        for (name, cost) in [
            ("Quiet Giant", mana(4, vec![ManaCostShard::Green])),
            ("Quiet Imp", mana(0, vec![ManaCostShard::Black])),
        ] {
            scenario
                .add_creature_to_hand(P0, name, 1, 1)
                .with_mana_cost(cost);
        }
        let burn = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Quiet Burn",
                true,
                "Quiet Burn deals 2 damage to target creature.",
            )
            .id();
        let raider = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
        scenario.with_mana_pool(P0, pool(ManaType::Green, 3));
        let mut runner = scenario.build();
        assert!(activate(&mut runner, mask, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 3 }),
            WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                assert_eq!(cards.as_slice(), &[drake][..]);
                Some(GameAction::SelectCards { cards: vec![drake] })
            }
            _ => None,
        });
        let look = |runner: &GameRunner| {
            let object = &runner.state().objects[&drake];
            (object.zone, object.face_down, object.power)
        };
        assert_eq!(look(&runner), (Zone::Battlefield, true, Some(2)));
        match unmasking {
            "attack" => {
                to_attack(&mut runner, P1);
                to_attack(&mut runner, P0);
                assert!(look(&runner).1);
                attack(&mut runner, vec![(drake, AttackTarget::Player(P1))]);
                assert!(runner.state().objects[&drake].tapped);
            }
            "burn" => cast_at(&mut runner, burn, &[TargetRef::Object(drake)]),
            _ => {
                to_attack(&mut runner, P1);
                attack(&mut runner, vec![(raider, AttackTarget::Player(P0))]);
                play_until(
                    &mut runner,
                    |runner| matches!(runner.state().waiting_for, WaitingFor::DeclareBlockers { player, .. } if player == P0),
                    |_| None,
                );
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![(drake, raider)],
                    })
                    .expect("blocks");
                assert!(look(&runner).1, "blocking alone reveals nothing");
                play_until(
                    &mut runner,
                    |runner| quiet(runner) && runner.state().phase == Phase::PostCombatMain,
                    |_| None,
                );
                assert_eq!(zone(&runner, raider), Zone::Graveyard);
            }
        }
        assert_eq!(look(&runner), (Zone::Battlefield, false, Some(5)));
        assert_eq!(runner.state().objects[&drake].name, "Quiet Drake");
    }
}

/// CR 608.2d: "você pode escolher" — quem não escolhe nenhuma paga a mana e fica com tudo na mão.
#[test]
fn illusionary_mask_may_be_activated_and_then_refused() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let mask = scenario
        .add_artifact_from_oracle(P0, "Illusionary Mask", MASK)
        .id();
    let drake = scenario
        .add_creature_to_hand(P0, "Quiet Drake", 5, 5)
        .with_mana_cost(mana(1, vec![ManaCostShard::Green]))
        .id();
    scenario.with_mana_pool(P0, pool(ManaType::Green, 3));
    let mut runner = scenario.build();
    assert!(activate(&mut runner, mask, 0));
    let mut asked = 0;
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 3 }),
        WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
        WaitingFor::ChooseFromZoneChoice { .. } => {
            asked += 1;
            Some(GameAction::SelectCards { cards: vec![] })
        }
        _ => None,
    });
    assert_eq!(asked, 1);
    assert_eq!(zone(&runner, drake), Zone::Hand);
    assert!(!runner.state().objects[&drake].face_down);
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
    assert_eq!(runner.state().battlefield.len(), 1);
}
