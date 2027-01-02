//! Cobertura de cartas, 31/12/2026: nomes de uma expansão, escolhas em rodada, o que volta
//! junto com o desvirar.

use engine::game::combat::AttackTarget;
use engine::game::deck_loading::DeckEntry;
use engine::game::game_object::BackFaceData;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card::CardFace;
use engine::types::card_type::{CardType, CoreType};
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, PlayerDeckPool, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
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
// City in a Bottle, Golgothian Sylex
// ---------------------------------------------------------------------------

const BOTTLE: &str = "Whenever one or more other nontoken permanents with a name originally printed in the Arabian Nights expansion are on the battlefield, their controllers sacrifice them.\nPlayers can't cast spells or play lands with a name originally printed in the Arabian Nights expansion.";
const SYLEX: &str = "{1}, {T}: Each nontoken permanent with a name originally printed in the Antiquities expansion is sacrificed by its controller.";

/// CR 603.8 + CR 201.2: cada um sacrifica as suas; a própria City in a Bottle e os outros nomes
/// ficam, e ninguém conjura nem joga uma carta com nome de lá.
#[test]
fn city_in_a_bottle_clears_the_old_names_and_shuts_the_door() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let ape = scenario.add_creature(P1, "Kird Ape", 1, 1).id();
    let desert = scenario.add_land(P2, "Desert").id();
    let brass = scenario.add_land(P0, "City of Brass").id();
    let bear = scenario.add_creature(P2, "Quiet Bear", 2, 2).id();
    let bottle = scenario
        .add_artifact_to_hand_from_oracle(P0, "City in a Bottle", BOTTLE)
        .id();
    let camel = scenario.add_creature_to_hand(P0, "Camel", 0, 1).id();
    let elk = scenario.add_creature_to_hand(P0, "Quiet Elk", 2, 2).id();
    let library = scenario.add_land_to_hand(P0, "Library of Alexandria").id();
    let meadow = scenario.add_land_to_hand(P0, "Quiet Meadow").id();
    let mut runner = scenario.build();
    cast(&mut runner, bottle);
    settle(&mut runner, |_| None);
    assert_eq!(
        [ape, desert, brass].map(|id| zone(&runner, id)),
        [Zone::Graveyard; 3]
    );
    assert_eq!(
        [bottle, bear].map(|id| zone(&runner, id)),
        [Zone::Battlefield; 2]
    );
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
    let try_land = |runner: &mut GameRunner, id: ObjectId| {
        let card_id = runner.state().objects[&id].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: id,
                card_id,
            })
            .is_ok()
    };
    assert!(!try_cast(&mut runner, camel));
    assert!(!try_land(&mut runner, library));
    assert!(try_land(&mut runner, meadow));
    assert!(try_cast(&mut runner, elk));
}

/// Só os nomes de Antiquities, de todos os jogadores, e a própria Sylex entre eles.
#[test]
fn golgothian_sylex_takes_every_antiquities_name() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let sylex = scenario
        .add_artifact_from_oracle(P0, "Golgothian Sylex", SYLEX)
        .id();
    let atog = scenario.add_creature(P1, "Atog", 1, 2).id();
    let mine = scenario.add_land(P2, "Urza's Mine").id();
    let ape = scenario.add_creature(P2, "Kird Ape", 1, 1).id();
    scenario.with_mana_pool(P0, colorless(1));
    let mut runner = scenario.build();
    assert!(activate(&mut runner, sylex, 0));
    settle(&mut runner, |_| None);
    assert_eq!(
        [sylex, atog, mine].map(|id| zone(&runner, id)),
        [Zone::Graveyard; 3]
    );
    assert_eq!(zone(&runner, ape), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Apocalypse Chime
// ---------------------------------------------------------------------------

const CHIME: &str = "{2}, {T}, Sacrifice this artifact: Destroy all nontoken permanents with a name originally printed in the Homelands expansion. They can't be regenerated.";

/// CR 201.2: destrói os nomes de Homelands de todos os jogadores e mais nada.
#[test]
fn apocalypse_chime_destroys_only_homelands_names() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let chime = scenario
        .add_artifact_from_oracle(P0, "Apocalypse Chime", CHIME)
        .id();
    let baron = scenario.add_creature(P1, "Baron Sengir", 5, 5).id();
    let sister = scenario.add_creature(P2, "Serra Paladin", 2, 2).id();
    let atog = scenario.add_creature(P2, "Atog", 1, 2).id();
    scenario.with_mana_pool(P0, colorless(2));
    let mut runner = scenario.build();
    assert!(activate(&mut runner, chime, 0));
    settle(&mut runner, |_| None);
    assert_eq!(
        [chime, baron, sister].map(|id| zone(&runner, id)),
        [Zone::Graveyard; 3]
    );
    assert_eq!(zone(&runner, atog), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Artificer's Hex
// ---------------------------------------------------------------------------

const HEX: &str = "Enchant Equipment\nAt the beginning of your upkeep, if enchanted Equipment is attached to a creature, destroy that creature.";

/// CR 603.4: destrói quem carrega o Equipamento encantado, e só com ele anexado.
#[test]
fn artificers_hex_destroys_whoever_carries_the_equipment() {
    for equipped in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let blade = scenario
            .add_artifact_from_oracle(
                P0,
                "Quiet Blade",
                "Equipped creature gets +1/+1.\nEquip {0}",
            )
            .with_subtypes(vec!["Equipment"])
            .id();
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let elk = scenario.add_creature(P0, "Quiet Elk", 2, 2).id();
        let hex = scenario
            .add_enchantment_to_hand_from_oracle(P0, "Artificer's Hex", HEX)
            .with_subtypes(vec!["Aura"])
            .id();
        let mut runner = scenario.build();
        cast_at(&mut runner, hex, &[TargetRef::Object(blade)]);
        assert_eq!(zone(&runner, hex), Zone::Battlefield);
        if equipped {
            assert!(activate(&mut runner, blade, 0));
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(bear)),
                _ => None,
            });
        }
        play_until(
            &mut runner,
            |runner| at(P0, Phase::Draw)(runner) && runner.state().turn_number > 1,
            |_| None,
        );
        assert_eq!(zone(&runner, bear) == Zone::Graveyard, equipped);
        assert_eq!(
            [elk, blade].map(|id| zone(&runner, id)),
            [Zone::Battlefield; 2]
        );
    }
}

// ---------------------------------------------------------------------------
// Thieves' Auction
// ---------------------------------------------------------------------------

const THIEVES: &str = "Exile all nontoken permanents. Starting with you, each player chooses one of the exiled cards and puts it onto the battlefield tapped under their control. Repeat this process until all cards exiled this way have been chosen.";

/// CR 608.2c: começa por você, segue a ordem do turno e vai até acabar; uma carta exilada antes
/// por outra coisa não entra na partilha.
#[test]
fn thieves_auction_deals_the_board_out_one_by_one() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let board: Vec<ObjectId> = (0..5)
        .map(|index| {
            scenario
                .add_creature(P1, &format!("Quiet Bear {index}"), 2, 2)
                .id()
        })
        .collect();
    let stray = scenario.add_creature_to_exile(P2, "Quiet Stray", 1, 1).id();
    let auction = scenario
        .add_spell_to_hand_from_oracle(P0, "Thieves' Auction", false, THIEVES)
        .id();
    let mut runner = scenario.build();
    let mut asked = vec![];
    cast(&mut runner, auction);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::EffectZoneChoice { player, cards, .. } => {
            assert!(cards.iter().all(|id| board.contains(id)));
            asked.push(*player);
            Some(GameAction::SelectCards {
                cards: vec![cards[0]],
            })
        }
        _ => None,
    });
    let held = |player: PlayerId| {
        board
            .iter()
            .filter(|id| {
                let object = &runner.state().objects[*id];
                object.zone == Zone::Battlefield && object.controller == player && object.tapped
            })
            .count()
    };
    assert_eq!([P0, P1, P2].map(held), [2, 2, 1]);
    assert_eq!(asked[..4], [P0, P1, P2, P0]);
    assert_eq!(zone(&runner, stray), Zone::Exile);
}

// ---------------------------------------------------------------------------
// Tunnel Vision
// ---------------------------------------------------------------------------

const TUNNEL: &str = "Choose a card name. Target player reveals cards from the top of their library until a card with that name is revealed. If it is, that player puts the rest of the revealed cards into their graveyard and puts the card with the chosen name on top of their library. Otherwise, the player shuffles.";

/// CR 201.4: com a carta lá, o que veio antes vai para o cemitério e ela fica no topo; sem ela,
/// só embaralha.
#[test]
fn tunnel_vision_mills_down_to_the_named_card() {
    for name in ["Quiet Card 5", "Quiet Nothing"] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P1]);
        let tunnel = scenario
            .add_spell_to_hand_from_oracle(P0, "Tunnel Vision", false, TUNNEL)
            .id();
        let mut runner = scenario.build();
        runner.state_mut().all_card_names = std::sync::Arc::from([name.to_string()]);
        cast(&mut runner, tunnel);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Player(P1)),
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: name.to_string(),
            }),
            _ => None,
        });
        let state = runner.state();
        let library = &state.players[1].library;
        if name == "Quiet Card 5" {
            // As cartas de 11 a 6 estavam acima dela.
            assert_eq!((library.len(), state.players[1].graveyard.len()), (6, 6));
            assert_eq!(state.objects[&library[0]].name, name);
        } else {
            assert_eq!((library.len(), state.players[1].graveyard.len()), (12, 0));
        }
    }
}

// ---------------------------------------------------------------------------
// Suppression Ray
// ---------------------------------------------------------------------------

const RAY: &str = "Tap all creatures target player controls. You may pay any amount of {E}. If you do, choose up to that many creatures tapped this way. Put a stun counter on each of them. (If a permanent with a stun counter would become untapped, remove one from it instead.)";

/// CR 608.2c: só entre as criaturas que a mágica virou, até a quantidade de {E} paga.
#[test]
fn suppression_ray_stuns_as_many_as_you_pay_for() {
    for paid in [2, 0] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let board: Vec<ObjectId> = (0..3)
            .map(|index| {
                scenario
                    .add_creature(P2, &format!("Quiet Bear {index}"), 2, 2)
                    .id()
            })
            .collect();
        let resting = scenario.add_creature(P2, "Quiet Sleeper", 2, 2).id();
        let bystander = scenario.add_creature(P1, "Quiet Elk", 2, 2).id();
        let ray = scenario
            .add_spell_to_hand_from_oracle(P0, "Suppression Ray", false, RAY)
            .id();
        let mut runner = scenario.build();
        runner.state_mut().players[0].energy = 3;
        runner
            .state_mut()
            .objects
            .get_mut(&resting)
            .expect("it")
            .tapped = true;
        cast(&mut runner, ray);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Player(P2)),
            WaitingFor::OptionalEffectChoice { .. } => accept(),
            WaitingFor::PayAmountChoice { max, .. } => {
                assert_eq!(*max, 3);
                Some(GameAction::SubmitPayAmount { amount: paid })
            }
            WaitingFor::ChooseObjectsSelection { eligible, max, .. } => {
                assert_eq!((eligible.len(), *max), (3, Some(paid)));
                Some(GameAction::SelectTargets {
                    targets: board[..2].iter().map(|id| TargetRef::Object(*id)).collect(),
                })
            }
            _ => None,
        });
        let stunned = |id: ObjectId| counters(&runner, id, &CounterType::Stun);
        let expected = if paid == 2 { [1, 1, 0] } else { [0; 3] };
        assert_eq!(
            [0, 1, 2].map(|index: usize| stunned(board[index])),
            expected
        );
        assert!(board.iter().all(|id| runner.state().objects[id].tapped));
        assert!(!runner.state().objects[&bystander].tapped);
        assert_eq!(runner.state().players[0].energy, 3 - paid);
    }
}

// ---------------------------------------------------------------------------
// Undiscovered Paradise
// ---------------------------------------------------------------------------

const PARADISE: &str = "{T}: Add one mana of any color. During your next untap step, as you untap your permanents, return this land to its owner's hand.";

/// CR 502.3: volta na sua etapa de desvirar, não na dos outros, e só se você a usou.
#[test]
fn undiscovered_paradise_comes_back_with_your_untap() {
    for used in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let paradise = scenario
            .add_land_from_oracle(P0, "Undiscovered Paradise", PARADISE)
            .id();
        let mut runner = scenario.build();
        if used {
            assert!(activate(&mut runner, paradise, 0));
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::ChooseManaColor { .. } => Some(GameAction::ChooseManaColor {
                    choice: engine::types::game_state::ManaChoice::SingleColor(ManaType::Blue),
                    count: 1,
                }),
                _ => None,
            });
        }
        play_until(&mut runner, at(P2, Phase::End), |_| None);
        assert_eq!(zone(&runner, paradise), Zone::Battlefield);
        play_until(&mut runner, at(P0, Phase::Upkeep), |_| None);
        let expected = if used { Zone::Hand } else { Zone::Battlefield };
        assert_eq!(zone(&runner, paradise), expected);
    }
}

// ---------------------------------------------------------------------------
// Dralnu, Lich Lord
// ---------------------------------------------------------------------------

const DRALNU: &str = "If damage would be dealt to Dralnu, sacrifice that many permanents instead.\n{T}: Target instant or sorcery card in your graveyard gains flashback until end of turn. The flashback cost is equal to its mana cost. (You may cast that card from your graveyard for its flashback cost. Then exile it.)";

/// CR 614.6: o dano não acontece; quem controla o Dralnu sacrifica a mesma quantidade, à escolha.
#[test]
fn dralnu_turns_damage_into_sacrifices() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let dralnu = scenario
        .add_creature_from_oracle(P0, "Dralnu, Lich Lord", 3, 3, DRALNU)
        .id();
    let relics: Vec<ObjectId> = (0..3)
        .map(|index| {
            scenario
                .add_artifact_from_oracle(P0, &format!("Quiet Relic {index}"), "")
                .id()
        })
        .collect();
    let other = scenario.add_artifact_from_oracle(P1, "Quiet Idol", "").id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Quiet Sting",
            true,
            "Quiet Sting deals 2 damage to target creature.",
        )
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, bolt);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(dralnu)),
        WaitingFor::EffectZoneChoice { player, cards, .. } => {
            assert_eq!(*player, P0);
            assert!(!cards.contains(&other));
            Some(GameAction::SelectCards {
                cards: relics[..2].to_vec(),
            })
        }
        _ => None,
    });
    assert_eq!(runner.state().objects[&dralnu].damage_marked, 0);
    assert_eq!(
        relics
            .iter()
            .map(|id| zone(&runner, *id))
            .collect::<Vec<_>>(),
        [Zone::Graveyard, Zone::Graveyard, Zone::Battlefield]
    );
}

// ---------------------------------------------------------------------------
// Close Encounter
// ---------------------------------------------------------------------------

const ENCOUNTER: &str = "As an additional cost to cast this spell, choose a creature you control or a warped creature card you own in exile.\nClose Encounter deals damage equal to the power of the chosen creature or card to target creature.";

/// CR 702.185b: vale uma criatura sua ou uma carta sua exilada pelo warp; uma carta exilada por
/// outra coisa, uma da mão e a do oponente não.
#[test]
fn close_encounter_borrows_the_power_of_a_warped_card() {
    for from_exile in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let warped = scenario.add_creature_to_exile(P0, "Quiet Comet", 5, 5).id();
        let stray = scenario.add_creature_to_exile(P0, "Quiet Stray", 6, 6).id();
        let held = scenario.add_creature_to_hand(P0, "Quiet Elk", 7, 7).id();
        let foe = scenario.add_creature(P1, "Quiet Giant", 1, 9).id();
        let encounter = scenario
            .add_spell_to_hand_from_oracle(P0, "Close Encounter", true, ENCOUNTER)
            .id();
        let mut runner = scenario.build();
        runner
            .state_mut()
            .objects
            .get_mut(&warped)
            .expect("warped")
            .casting_permissions
            .push(engine::types::ability::CastingPermission::WarpExile {
                castable_after_turn: 0,
            });
        cast(&mut runner, encounter);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(foe)),
            WaitingFor::PayCost { choices, .. } => {
                assert!(choices.contains(&bear) && choices.contains(&warped));
                assert!(!choices.contains(&stray) && !choices.contains(&held));
                assert!(!choices.contains(&foe));
                Some(GameAction::SelectCards {
                    cards: vec![if from_exile { warped } else { bear }],
                })
            }
            _ => None,
        });
        let dealt = if from_exile { 5 } else { 2 };
        assert_eq!(runner.state().objects[&foe].damage_marked, dealt);
        assert_eq!(zone(&runner, warped), Zone::Exile, "it stays where it is");
    }
}

// ---------------------------------------------------------------------------
// Araumi of the Dead Tide
// ---------------------------------------------------------------------------

const ARAUMI: &str = "{T}, Exile cards from your graveyard equal to the number of opponents you have: Target creature card in your graveyard gains encore until end of turn. The encore cost is equal to its mana cost. (Exile the creature card and pay its mana cost: For each opponent, create a token copy that attacks that opponent this turn if able. They gain haste. Sacrifice them at the beginning of the next end step. Activate only as a sorcery.)";

/// CR 702.141a: com dois oponentes o custo exila duas cartas, e o encore cria uma ficha para cada.
#[test]
fn araumi_gives_encore_for_a_card_per_opponent() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let araumi = scenario
        .add_creature_from_oracle(P0, "Araumi of the Dead Tide", 1, 4, ARAUMI)
        .id();
    let bear = scenario
        .add_creature_to_graveyard(P0, "Quiet Bear", 2, 2)
        .with_mana_cost(mana(1, vec![ManaCostShard::Green]))
        .id();
    let fodder: Vec<ObjectId> = (0..2)
        .map(|index| {
            scenario
                .add_spell_to_graveyard(P0, &format!("Quiet Verse {index}"), false)
                .id()
        })
        .collect();
    let mut pool_of = pool(ManaType::Green, 1);
    pool_of.extend(colorless(1));
    scenario.with_mana_pool(P0, pool_of);
    let mut runner = scenario.build();
    assert!(activate(&mut runner, araumi, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(bear)),
        WaitingFor::PayCost { count, .. } => {
            assert_eq!(*count, 2);
            Some(GameAction::SelectCards {
                cards: fodder.clone(),
            })
        }
        _ => None,
    });
    assert!(fodder.iter().all(|id| zone(&runner, *id) == Zone::Exile));
    let encore = runner
        .state()
        .objects
        .get(&bear)
        .map_or(0, |object| object.abilities.len());
    assert!(activate(&mut runner, bear, encore), "encore for {{1}}{{G}}");
    settle(&mut runner, |_| None);
    let tokens = runner
        .state()
        .objects
        .values()
        .filter(|object| object.is_token && object.name == "Quiet Bear")
        .count();
    assert_eq!((tokens, zone(&runner, bear)), (2, Zone::Exile));
}

// ---------------------------------------------------------------------------
// Chiss-Goria, Forge Tyrant
// ---------------------------------------------------------------------------

const CHISS: &str = "Affinity for artifacts (This spell costs {1} less to cast for each artifact you control.)\nFlying, haste\nWhenever Chiss-Goria attacks, exile the top five cards of your library. You may cast an artifact spell from among them this turn. If you do, it has affinity for artifacts.";

/// CR 702.41a: três artefatos seus pagam os {3} da carta exilada, e só uma pode ser conjurada.
#[test]
fn chiss_goria_casts_one_exiled_artifact_with_affinity() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let tyrant = scenario
        .add_creature_from_oracle(P0, "Chiss-Goria, Forge Tyrant", 5, 4, CHISS)
        .id();
    for index in 0..3 {
        scenario.add_artifact_from_oracle(P0, &format!("Quiet Relic {index}"), "");
    }
    let golems: Vec<ObjectId> = (0..2)
        .map(|index| {
            scenario
                .add_creature_to_library_top(P0, &format!("Quiet Golem {index}"), 3, 3)
                .as_artifact_creature()
                .with_mana_cost(mana(3, vec![]))
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    to_attack(&mut runner, P0);
    attack(&mut runner, vec![(tyrant, AttackTarget::Player(P1))]);
    play_until(
        &mut runner,
        |runner| {
            runner.state().active_player == P0
                && runner.state().phase == Phase::PostCombatMain
                && quiet(runner)
        },
        |_| None,
    );
    assert!(golems.iter().all(|id| zone(&runner, *id) == Zone::Exile));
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
    assert!(try_cast(&mut runner, golems[0]), "nothing left to pay");
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, golems[0]), Zone::Battlefield);
    assert!(!try_cast(&mut runner, golems[1]), "only one of them");
}

// ---------------------------------------------------------------------------
// Ashiok, Wicked Manipulator
// ---------------------------------------------------------------------------

const ASHIOK: &str = "If you would pay life while your library has at least that many cards in it, exile that many cards from the top of your library instead.\n[+1]: Look at the top two cards of your library. Exile one of them and put the other into your hand.\n[−2]: Create two 1/1 black Nightmare creature tokens with \"At the beginning of combat on your turn, if a card was put into exile this turn, put a +1/+1 counter on this token.\"\n[−7]: Target player exiles the top X cards of their library, where X is the total mana value of cards you own in exile.";

/// CR 118.11: a vida não sai; saem as cartas. Com menos cartas que o pedido, paga vida.
#[test]
fn ashiok_pays_life_with_the_library() {
    for shelf in [5, 2] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        for index in 0..shelf {
            scenario.add_card_to_library_top(P0, &format!("Quiet Card {index}"));
        }
        scenario.add_planeswalker_from_oracle(
            P0,
            "Ashiok, Wicked Manipulator",
            "Ashiok",
            5,
            ASHIOK,
        );
        let well = scenario
            .add_artifact_from_oracle(P0, "Quiet Well", "Pay 3 life: You gain 1 life.")
            .id();
        let mut runner = scenario.build();
        assert!(activate(&mut runner, well, 0));
        settle(&mut runner, |_| None);
        let library = runner.state().players[0].library.len();
        if shelf == 5 {
            assert_eq!(
                (runner.life(P0), library, runner.state().exile.len()),
                (21, 2, 3)
            );
        } else {
            assert_eq!(
                (runner.life(P0), library, runner.state().exile.len()),
                (18, 2, 0)
            );
        }
    }
}

/// [+1]: uma vai para o exílio, a outra para a mão. [−2]: as fichas crescem no combate se uma
/// carta foi para o exílio no turno.
#[test]
fn ashiok_feeds_the_nightmares() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let ashiok = scenario
        .add_planeswalker_from_oracle(P0, "Ashiok, Wicked Manipulator", "Ashiok", 5, ASHIOK)
        .id();
    let mut runner = scenario.build();
    let answer = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::DigChoice { cards, .. } => Some(GameAction::SelectCards {
            cards: vec![cards[0]],
        }),
        _ => None,
    };
    let nightmares = |runner: &GameRunner| -> Vec<u32> {
        runner
            .state()
            .objects
            .values()
            .filter(|object| object.is_token && object.zone == Zone::Battlefield)
            .map(|object| {
                object
                    .counters
                    .get(&CounterType::Plus1Plus1)
                    .copied()
                    .unwrap_or(0)
            })
            .collect()
    };
    assert!(activate(&mut runner, ashiok, 1));
    settle(&mut runner, answer);
    assert_eq!(nightmares(&runner), vec![0, 0]);
    play_until(&mut runner, at(P0, Phase::End), answer);
    assert_eq!(nightmares(&runner), vec![0, 0], "nothing was exiled");
    play_until(
        &mut runner,
        |runner| runner.state().turn_number > 2 && at(P0, Phase::PreCombatMain)(runner),
        answer,
    );
    let hand = runner.state().players[0].hand.len();
    assert!(activate(&mut runner, ashiok, 0));
    settle(&mut runner, answer);
    assert_eq!(runner.state().players[0].hand.len(), hand + 1);
    assert_eq!(runner.state().exile.len(), 1);
    play_until(&mut runner, at(P0, Phase::End), answer);
    assert_eq!(nightmares(&runner), vec![1, 1]);
}

// ---------------------------------------------------------------------------
// Enduring Angel, Megatron
// ---------------------------------------------------------------------------

/// O outro lado de uma carta de duas faces, sem habilidades.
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

const ANGEL: &str = "Flying, double strike\nYou have hexproof.\nIf your life total would be reduced to 0 or less, instead transform this creature and your life total becomes 3. Then if this creature didn't transform this way, you lose the game.";

/// CR 119.3 + CR 614.1a: por dano ou por vida paga, a perda que levaria a 0 vira a transformação;
/// uma perda menor passa; uma cópia de uma face só perde o jogo.
#[test]
fn enduring_angel_turns_the_last_loss_into_three_life() {
    for (loss, two_faces) in [(7, true), (4, true), (7, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_life(P0, 6);
        let angel = scenario
            .add_creature_from_oracle(P0, "Enduring Angel", 3, 3, ANGEL)
            .id();
        let sting = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Quiet Sting",
                true,
                &format!("Quiet Sting deals {loss} damage to you."),
            )
            .id();
        let mut runner = scenario.build();
        if two_faces {
            runner
                .state_mut()
                .objects
                .get_mut(&angel)
                .expect("angel")
                .back_face = Some(other_face("Angelic Enforcer", vec![CoreType::Creature]));
        }
        cast(&mut runner, sting);
        play_until(
            &mut runner,
            |runner| {
                quiet(runner) || matches!(runner.state().waiting_for, WaitingFor::GameOver { .. })
            },
            |_| None,
        );
        let turned = runner.state().objects[&angel].transformed;
        match (loss, two_faces) {
            (4, _) => assert_eq!((runner.life(P0), turned), (2, false)),
            (_, true) => assert_eq!((runner.life(P0), turned), (3, true)),
            (_, false) => assert!(runner.state().players[0].is_eliminated),
        }
    }
}

const MEGATRON: &str = "Living metal (During your turn, this Vehicle is also a creature.)\nWhenever Megatron attacks, you may sacrifice another artifact. When you do, Megatron deals damage equal to the sacrificed artifact's mana value to target creature. If excess damage would be dealt to that creature this way, instead that damage is dealt to that creature's controller and you convert Megatron.";

/// CR 120.4a: com sobra, ela vai para o controlador e o Megatron converte; sem sobra, nada disso.
#[test]
fn megatron_converts_only_on_excess_damage() {
    for toughness in [2, 5] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let megatron = scenario
            .add_creature_from_oracle(P0, "Megatron, Destructive Force", 4, 5, MEGATRON)
            .id();
        let relic = scenario
            .add_artifact_from_oracle(P0, "Quiet Relic", "")
            .with_mana_cost(mana(5, vec![]))
            .id();
        let foe = scenario.add_creature(P2, "Quiet Bear", 2, toughness).id();
        let mut runner = scenario.build();
        runner
            .state_mut()
            .objects
            .get_mut(&megatron)
            .expect("megatron")
            .back_face = Some(other_face(
            "Megatron, Tyrant",
            vec![CoreType::Artifact, CoreType::Creature],
        ));
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(megatron, AttackTarget::Player(P1))]);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => accept(),
            WaitingFor::EffectZoneChoice { .. } => {
                Some(GameAction::SelectCards { cards: vec![relic] })
            }
            WaitingFor::TriggerTargetSelection { .. } => aim(TargetRef::Object(foe)),
            _ => None,
        });
        assert_eq!(zone(&runner, relic), Zone::Graveyard);
        assert_eq!(runner.life(P2), if toughness == 2 { 17 } else { 20 });
        assert_eq!(
            runner.state().objects[&megatron].transformed,
            toughness == 2
        );
        assert_eq!(zone(&runner, foe), Zone::Graveyard);
    }
}

// ---------------------------------------------------------------------------
// Potential Horizon, Rising Chicane
// ---------------------------------------------------------------------------

const HORIZON: &str = "If you were the starting player, this land enters tapped.\n{T}, Sacrifice this land: Search your library for a land card with a basic land type, put it onto the battlefield, then shuffle.";

/// CR 103.1: entra virado só para quem começou o jogo.
#[test]
fn potential_horizon_is_tapped_only_for_the_starting_player() {
    for starting in [P0, P1] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let horizon = scenario
            .add_land_to_hand(P0, "Potential Horizon")
            .from_oracle_text(HORIZON)
            .id();
        let mut runner = scenario.build();
        runner.state_mut().current_starting_player = starting;
        let card_id = runner.state().objects[&horizon].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: horizon,
                card_id,
            })
            .expect("plays");
        assert_eq!(runner.state().objects[&horizon].tapped, starting == P0);
    }
}

const CHICANE: &str = "If you were the starting player, this land enters tapped.\nStart your engines!\n{T}: Add {C}.\nMax speed — At the beginning of combat on your turn, this land becomes a 2/2 Construct creature in addition to its other types until end of turn.";

/// CR 103.1 + CR 702.178a: entra virada só para quem começou, e só vira criatura na velocidade
/// máxima.
#[test]
fn rising_chicane_is_tapped_for_the_starter_and_races_at_max_speed() {
    for (starting, speed) in [(P0, 4), (P1, 4), (P1, 3)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let chicane = scenario
            .add_land_to_hand(P0, "Rising Chicane")
            .from_oracle_text(CHICANE)
            .id();
        let mut runner = scenario.build();
        runner.state_mut().current_starting_player = starting;
        let card_id = runner.state().objects[&chicane].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: chicane,
                card_id,
            })
            .expect("plays");
        assert_eq!(runner.state().objects[&chicane].tapped, starting == P0);
        runner.state_mut().players[0].speed = Some(speed);
        play_until(&mut runner, at(P0, Phase::BeginCombat), |_| None);
        let land = &runner.state().objects[&chicane];
        assert!(land.card_types.core_types.contains(&CoreType::Land));
        let races = land.card_types.core_types.contains(&CoreType::Creature);
        assert_eq!(races, speed == 4);
        if races {
            assert_eq!((land.power, land.toughness), (Some(2), Some(2)));
        }
    }
}

// ---------------------------------------------------------------------------
// Raging River
// ---------------------------------------------------------------------------

const RIVER: &str = "Whenever one or more creatures you control attack, each defending player divides all creatures without flying they control into a \"left\" pile and a \"right\" pile. Then, for each attacking creature you control, choose \"left\" or \"right.\" That creature can't be blocked this combat except by creatures with flying and creatures in a pile with the chosen label.";

/// CR 700.3 + CR 509.1b: quem defende divide as próprias criaturas sem voar; o atacante só é
/// bloqueado pelo lado escolhido e por quem voa.
#[test]
fn raging_river_lets_one_bank_block() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_enchantment_from_oracle(P0, "Raging River", RIVER);
    let ox = scenario.add_creature(P0, "Quiet Ox", 3, 3).id();
    let near = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
    let far = scenario.add_creature(P1, "Quiet Elk", 2, 2).id();
    let bird = scenario.add_creature(P1, "Quiet Bird", 1, 1).flying().id();
    let other = scenario.add_creature(P2, "Quiet Goat", 1, 1).id();
    let mut runner = scenario.build();
    to_attack(&mut runner, P0);
    attack(&mut runner, vec![(ox, AttackTarget::Player(P1))]);
    let mut asked = vec![];
    play_until(
        &mut runner,
        |runner| {
            matches!(
                runner.state().waiting_for,
                WaitingFor::DeclareBlockers { .. }
            )
        },
        |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice {
                player,
                decision_subject_id,
                ..
            } => {
                let creature = decision_subject_id.expect("which creature");
                asked.push((*player, creature));
                let side = if creature == near { "Left" } else { "Right" };
                Some(GameAction::ChooseOption {
                    choice: side.to_string(),
                })
            }
            _ => None,
        },
    );
    assert_eq!(asked, vec![(P1, near), (P1, far), (P0, ox)]);
    let WaitingFor::DeclareBlockers {
        valid_block_targets,
        ..
    } = &runner.state().waiting_for
    else {
        unreachable!()
    };
    let may_block = |id: ObjectId| {
        valid_block_targets
            .get(&id)
            .is_some_and(|attackers| attackers.contains(&ox))
    };
    assert_eq!(
        [near, far, bird, other].map(may_block),
        [false, true, true, false]
    );
}

// ---------------------------------------------------------------------------
// Extrapolate the Impossible
// ---------------------------------------------------------------------------

const EXTRAPOLATE: &str = "You may reveal exactly two cards you own with different names from outside the game. An opponent chooses one of them. You put that card into your hand.";

/// CR 400.11b: dois nomes diferentes, o oponente que você indicar escolhe, e só essa entra no
/// jogo. Com um nome só lá fora, nada acontece.
#[test]
fn extrapolate_lets_an_opponent_pick_between_two_cards() {
    for names in [
        vec!["Quiet Moon", "Quiet Sun", "Quiet Star"],
        vec!["Quiet Moon"],
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let extrapolate = scenario
            .add_spell_to_hand_from_oracle(P0, "Extrapolate the Impossible", false, EXTRAPOLATE)
            .id();
        let mut runner = scenario.build();
        let entry = |name: &&str| DeckEntry {
            card: CardFace {
                name: name.to_string(),
                ..Default::default()
            },
            count: 2,
        };
        runner.state_mut().deck_pools = vec![PlayerDeckPool {
            player: P0,
            current_sideboard: std::sync::Arc::new(names.iter().map(entry).collect()),
            ..Default::default()
        }];
        let mut asked = vec![];
        cast(&mut runner, extrapolate);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => accept(),
            WaitingFor::NamedChoice {
                player, options, ..
            } => {
                let choice = match asked.len() {
                    0 => "Quiet Moon".to_string(),
                    1 => {
                        assert!(options.iter().all(|option| option != "Quiet Moon"));
                        "Quiet Sun".to_string()
                    }
                    2 => "2".to_string(),
                    _ => {
                        assert_eq!(options, &["Quiet Moon", "Quiet Sun"]);
                        "Quiet Sun".to_string()
                    }
                };
                asked.push(*player);
                Some(GameAction::ChooseOption { choice })
            }
            _ => None,
        });
        let state = runner.state();
        let hand: Vec<&str> = state.players[0]
            .hand
            .iter()
            .map(|id| state.objects[id].name.as_str())
            .collect();
        if names.len() == 3 {
            assert_eq!(asked, vec![P0, P0, P0, P2]);
            assert_eq!(hand, ["Quiet Sun"]);
        } else {
            assert!(asked.is_empty() && hand.is_empty());
        }
    }
}

// ---------------------------------------------------------------------------
// Mordenkainen
// ---------------------------------------------------------------------------

const MORDENKAINEN: &str = "[+2]: Draw two cards, then put a card from your hand on the bottom of your library.\n[−2]: Create a blue Dog Illusion creature token with \"This token's power and toughness are each equal to twice the number of cards in your hand.\"\n[−10]: Exchange your hand and library, then shuffle. You get an emblem with \"You have no maximum hand size.\"";

/// [+2]: compra duas e devolve uma ao fundo. [−2]: a ficha acompanha o dobro da mão.
#[test]
fn mordenkainen_draws_two_and_makes_a_dog_the_size_of_the_hand() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    scenario.with_cards_in_hand(P0, &["Held One", "Held Two"]);
    let wizard = scenario
        .add_planeswalker_from_oracle(P0, "Mordenkainen", "Mordenkainen", 5, MORDENKAINEN)
        .id();
    let mut runner = scenario.build();
    let held = runner.state().players[0].hand[0];
    let answer = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::EffectZoneChoice { .. } => Some(GameAction::SelectCards { cards: vec![held] }),
        _ => None,
    };
    assert!(activate(&mut runner, wizard, 0));
    settle(&mut runner, answer);
    let player = &runner.state().players[0];
    assert_eq!((player.hand.len(), player.library.len()), (3, 11));
    assert_eq!(player.library.last(), Some(&held));
    play_until(
        &mut runner,
        |runner| runner.state().turn_number > 2 && at(P0, Phase::PreCombatMain)(runner),
        answer,
    );
    assert!(activate(&mut runner, wizard, 1));
    settle(&mut runner, answer);
    let state = runner.state();
    let hand = i32::try_from(state.players[0].hand.len()).expect("small hand");
    let dog = state
        .objects
        .values()
        .find(|object| object.is_token && object.zone == Zone::Battlefield)
        .expect("a dog");
    assert_eq!((dog.power, dog.toughness), (Some(2 * hand), Some(2 * hand)));
}

/// CR 701.12f: a mão e o grimório trocam inteiros; com o emblema a mão enorme não é descartada.
#[test]
fn mordenkainen_swaps_hand_and_library_for_good() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    scenario.with_cards_in_hand(P0, &["Held One", "Held Two"]);
    let wizard = scenario
        .add_planeswalker_from_oracle(P0, "Mordenkainen", "Mordenkainen", 10, MORDENKAINEN)
        .id();
    let mut runner = scenario.build();
    let held: Vec<ObjectId> = runner.state().players[0].hand.iter().copied().collect();
    assert!(activate(&mut runner, wizard, 2));
    settle(&mut runner, |_| None);
    let player = &runner.state().players[0];
    assert_eq!((player.hand.len(), player.library.len()), (12, 2));
    assert!(held.iter().all(|id| player.library.contains(id)));
    assert_eq!(zone(&runner, wizard), Zone::Graveyard);
    play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
    assert_eq!(runner.state().players[0].hand.len(), 12);
}
