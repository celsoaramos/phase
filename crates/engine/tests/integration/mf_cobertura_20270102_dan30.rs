//! Cartas antigas: nomes proibidos, a hidra que troca marcadores por dano, a armadura de cor, o
//! golem que se protege do que exilou, e as que leem terrenos da neve.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::Supertype;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::{Keyword, ProtectionTarget};
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, at, attack, blocked_combat, cast, colorless, give, libraries, offered, play_until,
    pool, settle, target, to_attack, zone, P2,
};

fn game() -> GameScenario {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario
}

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

fn stats(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let object = &runner.state().objects[&id];
    (object.power, object.toughness)
}

fn under_snow(runner: &mut GameRunner, land: ObjectId) {
    let object = runner.state_mut().objects.get_mut(&land).unwrap();
    object.card_types.supertypes.push(Supertype::Snow);
    object.base_card_types = object.card_types.clone();
}

fn castable(runner: &GameRunner, id: ObjectId) -> bool {
    offered(
        runner,
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == id),
    )
    .is_some()
}

fn playable(runner: &GameRunner, id: ObjectId) -> bool {
    offered(
        runner,
        |action| matches!(action, GameAction::PlayLand { object_id, .. } if *object_id == id),
    )
    .is_some()
}

/// CR 101.2 + CR 201.2: só o que tem o nome de uma permanente que não é ficha; antes ninguém
/// conseguia conjurar nada.
#[test]
fn cornered_market_stops_only_repeated_names() {
    let mut scenario = game();
    scenario.add_enchantment_from_oracle(P1, "Cornered Market", "Players can't cast spells with the same name as a nontoken permanent.\nPlayers can't play nonbasic lands with the same name as a nontoken permanent.");
    scenario.add_vanilla(P2, 2, 2);
    scenario.add_creature(P2, "Known Bear", 2, 2);
    scenario.add_land_from_oracle(P2, "Known Cave", "{T}: Add {C}.");
    let token = scenario.add_creature(P2, "Token Bear", 2, 2).id();
    let spells = ["Known Bear", "New Bear", "Token Bear"].map(|name| {
        scenario
            .add_creature_to_hand(P0, name, 2, 2)
            .with_mana_cost(free())
            .id()
    });
    let lands = ["Known Cave", "New Cave"].map(|name| scenario.add_land_to_hand(P0, name).id());
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    assert_eq!(spells.map(|id| castable(&runner, id)), [false, true, true]);
    assert_eq!(lands.map(|id| playable(&runner, id)), [false, true]);
}

/// CR 101.2: um efeito que fala de instantâneas e feitiços não trava as criaturas.
#[test]
fn a_ban_on_instants_and_sorceries_leaves_creatures_alone() {
    let mut scenario = game();
    scenario.add_enchantment_from_oracle(
        P0,
        "Hymn of the Wilds",
        "You can't cast instant or sorcery spells.",
    );
    let bear = scenario
        .add_creature_to_hand(P0, "New Bear", 2, 2)
        .with_mana_cost(free())
        .id();
    let word = scenario
        .add_spell_to_hand_from_oracle(P0, "Quick Word", true, "You gain 1 life.")
        .with_mana_cost(free())
        .id();
    let runner = scenario.build();
    assert!(castable(&runner, bear));
    assert!(!castable(&runner, word));
}

/// CR 201.4 + CR 101.4: dois nomes, um de cada um; mágicas e terrenos com eles ficam proibidos
/// para todos.
#[test]
fn null_chamber_locks_both_names() {
    let mut scenario = game();
    let chamber = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Null Chamber", "As this enchantment enters, you and an opponent each choose a card name other than a basic land card name.\nSpells with the chosen names can't be cast and lands with the chosen names can't be played.")
        .id();
    let bears = ["First Bear", "Second Bear"].map(|name| {
        scenario
            .add_creature_to_hand(P0, name, 2, 2)
            .with_mana_cost(free())
            .id()
    });
    let caves = ["Old Cave", "New Cave"].map(|name| scenario.add_land_to_hand(P0, name).id());
    let mut runner = scenario.build();
    runner.state_mut().all_card_names = ["First Bear", "Second Bear", "Old Cave", "New Cave"]
        .map(String::from)
        .to_vec()
        .into();
    cast(&mut runner, chamber);
    let mut choosers = vec![];
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::NamedChoice {
            player, options, ..
        } => {
            let choice = if options.len() == 2 {
                options[1].clone()
            } else {
                choosers.push(*player);
                ["First Bear", "Old Cave"][choosers.len() - 1].to_string()
            };
            Some(GameAction::ChooseOption { choice })
        }
        _ => None,
    });
    assert_eq!(choosers, [P0, P2]);
    assert_eq!(bears.map(|id| castable(&runner, id)), [false, true]);
    assert_eq!(caves.map(|id| playable(&runner, id)), [false, true]);
}

const ROCK_HYDRA: &str = "This creature enters with X +1/+1 counters on it.\nFor each 1 damage that would be dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from it and prevent that 1 damage.\n{R}: Prevent the next 1 damage that would be dealt to this creature this turn.\n{R}{R}{R}: Put a +1/+1 counter on this creature. Activate only during your upkeep.";

/// CR 615.1a: um marcador por ponto de dano, também com duas fontes ao mesmo tempo; o que passa
/// dos marcadores é dano de verdade.
#[test]
fn rock_hydra_trades_a_counter_for_each_damage() {
    for (counters, left, marked) in [(5u32, 1u32, 0u32), (3, 0, 1)] {
        let mut scenario = game();
        let hydra = scenario
            .add_creature_from_oracle(P0, "Rock Hydra", 0, 4, ROCK_HYDRA)
            .with_plus_counters(counters)
            .id();
        let blockers = [
            scenario.add_vanilla(P1, 2, 9),
            scenario.add_vanilla(P1, 2, 9),
        ];
        let mut runner = scenario.build();
        blocked_combat(
            &mut runner,
            &[hydra],
            blockers.map(|blocker| (blocker, hydra)).to_vec(),
        );
        play_until(
            &mut runner,
            |runner| runner.state().phase == Phase::PostCombatMain,
            |runner| match &runner.state().waiting_for {
                WaitingFor::AssignCombatDamage { total_damage, .. } => {
                    Some(GameAction::AssignCombatDamage {
                        mode: Default::default(),
                        assignments: vec![(blockers[0], *total_damage), (blockers[1], 0)],
                        trample_damage: 0,
                        controller_damage: 0,
                    })
                }
                _ => None,
            },
        );
        let object = &runner.state().objects[&hydra];
        let held = object
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0);
        assert_eq!((held, object.damage_marked), (left, marked));
    }
}

const CHROMATIC_ARMOR: &str = "Enchant creature\nAs this Aura enters, choose a color.\nThis Aura enters with a sleight counter on it.\nPrevent all damage that would be dealt to enchanted creature by sources of the last chosen color.\n{X}: Put a sleight counter on this Aura and choose a color. X is the number of sleight counters on this Aura.";

/// CR 607.2d: vale a última cor escolhida, e o custo cresce com os marcadores.
#[test]
fn chromatic_armor_follows_the_last_color() {
    let mut scenario = game();
    let armor = scenario
        .add_spell_to_hand(P0, "Chromatic Armor", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["enchant"], CHROMATIC_ARMOR)
        .with_mana_cost(free())
        .id();
    let knight = scenario.add_vanilla(P0, 2, 9);
    let bolts = [
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Red,
        ManaColor::Green,
    ]
    .map(|color| {
        scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Small Bolt",
                true,
                "Small Bolt deals 1 damage to target creature.",
            )
            .with_color(vec![color])
            .id()
    });
    let mut runner = scenario.build();
    let answer = |color: &'static str| {
        move |runner: &GameRunner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(knight)),
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: color.to_string(),
            }),
            _ => None,
        }
    };
    cast(&mut runner, armor);
    settle(&mut runner, answer("Red"));
    let marked = |runner: &GameRunner| runner.state().objects[&knight].damage_marked;
    for bolt in &bolts[..2] {
        cast(&mut runner, *bolt);
        settle(&mut runner, answer("Red"));
    }
    assert_eq!(marked(&runner), 1, "só o verde passou");
    give(&mut runner, P0, colorless(1));
    assert!(activate(&mut runner, armor, 0));
    settle(&mut runner, answer("Green"));
    for bolt in &bolts[2..] {
        cast(&mut runner, *bolt);
        settle(&mut runner, answer("Green"));
    }
    assert_eq!(marked(&runner), 2, "agora só o vermelho passou");
    give(&mut runner, P0, colorless(1));
    assert!(!activate(&mut runner, armor, 0), "agora custa dois");
}

/// CR 614.1c: as outras de mesmo nome saem, a que entra fica, e as dos outros não contam.
#[test]
fn sheltered_valley_replaces_the_old_one() {
    let text = "If this land would enter, instead sacrifice each other permanent named Sheltered Valley you control, then put this land onto the battlefield.\n{T}: Add {C}.";
    let mut scenario = game();
    let old = scenario
        .add_land_from_oracle(P0, "Sheltered Valley", text)
        .id();
    let theirs = scenario
        .add_land_from_oracle(P1, "Sheltered Valley", text)
        .id();
    let new = scenario
        .add_land_to_hand(P0, "Sheltered Valley")
        .from_oracle_text(text)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&new].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: new,
            card_id,
        })
        .expect("joga");
    settle(&mut runner, |_| None);
    assert_eq!(
        [old, theirs, new].map(|id| zone(&runner, id)),
        [Zone::Graveyard, Zone::Battlefield, Zone::Battlefield]
    );
}

const MIRROR_GOLEM: &str = "Imprint — When this creature enters, you may exile target card from a graveyard.\nThis creature has protection from each of the exiled card's card types. (Artifact, battle, creature, enchantment, instant, kindred, land, planeswalker, and sorcery are card types.)";

/// CR 702.16a + CR 607.2a: proteção contra cada tipo da carta exilada, e só contra eles.
#[test]
fn mirror_golem_is_safe_from_what_it_exiled() {
    for exiles in [true, false] {
        let mut scenario = game();
        let golem = scenario
            .add_artifact_to_hand_from_oracle(P0, "Mirror Golem", "")
            .as_artifact_creature()
            .from_oracle_text(MIRROR_GOLEM)
            .with_mana_cost(free())
            .id();
        let fodder = scenario
            .add_artifact_to_graveyard(P1, "Old Statue")
            .as_artifact_creature()
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, golem);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: exiles })
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                Some(target(fodder))
            }
            _ => None,
        });
        let wards: Vec<_> = runner.state().objects[&golem]
            .keywords
            .iter()
            .filter_map(|keyword| match keyword {
                Keyword::Protection(ProtectionTarget::CardType(quality)) => Some(quality.as_str()),
                _ => None,
            })
            .collect();
        let wanted: &[&str] = if exiles {
            &["artifacts", "creatures"]
        } else {
            &[]
        };
        assert_eq!(wards, wanted);
    }
}

/// CR 106.12a + CR 106.6: uma a mais por Ilha comum e duas por Ilha da neve, só para manutenção
/// cumulativa.
#[test]
fn snowfall_feeds_cumulative_upkeep() {
    for snow in [false, true] {
        let mut scenario = game();
        scenario.add_enchantment_from_oracle(P1, "Snowfall", "Whenever an Island is tapped for mana, its controller may add an additional {U}. If that Island is snow, its controller may add an additional {U}{U} instead. Spend this mana only to pay cumulative upkeep costs.");
        let island = scenario.add_basic_land(P0, ManaColor::Blue);
        let word = scenario
            .add_spell_to_hand_from_oracle(P0, "Blue Word", true, "You gain 1 life.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
                generic: 0,
            })
            .id();
        let mut runner = scenario.build();
        if snow {
            under_snow(&mut runner, island);
        }
        runner
            .act(GameAction::ActivateAbility {
                source_id: island,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("vira a Ilha");
        settle(&mut runner, |runner| {
            matches!(
                runner.state().waiting_for,
                WaitingFor::OptionalEffectChoice { .. }
            )
            .then_some(GameAction::DecideOptionalEffect { accept: true })
        });
        let mana = &runner.state().players[0].mana_pool;
        assert_eq!(mana.count_color(ManaType::Blue), if snow { 3 } else { 2 });
        assert!(!castable(&runner, word), "a mana extra não serve");
    }
}

const SNOWBLIND: &str = "Enchant creature\nEnchanted creature gets -X/-Y. If that creature is attacking, X is the number of snow lands defending player controls. Otherwise, X is the number of snow lands its controller controls. Y is equal to X or to enchanted creature's toughness minus 1, whichever is smaller.";

/// CR 613.4c + CR 508.5: parada, conta os terrenos da neve de quem a controla; atacando, os do
/// jogador defensor; a resistência nunca cai abaixo de 1.
#[test]
fn snowblind_counts_snow_on_the_right_side() {
    let mut scenario = game();
    let bear = scenario.add_vanilla(P0, 5, 3);
    let aura = scenario
        .add_spell_to_hand(P0, "Snowblind", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["enchant"], SNOWBLIND)
        .with_mana_cost(free())
        .id();
    let mut snow = vec![scenario.add_basic_land(P0, ManaColor::Green)];
    snow.extend((0..4).map(|_| scenario.add_basic_land(P1, ManaColor::Green)));
    scenario.add_basic_land(P0, ManaColor::Green);
    let mut runner = scenario.build();
    for land in snow {
        under_snow(&mut runner, land);
    }
    cast(&mut runner, aura);
    settle(&mut runner, |runner| {
        matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        )
        .then(|| target(bear))
    });
    assert_eq!(
        stats(&runner, bear),
        (Some(4), Some(2)),
        "uma terra da neve minha"
    );
    to_attack(&mut runner, P0);
    attack(
        &mut runner,
        vec![(bear, engine::types::attack_target::AttackTarget::Player(P1))],
    );
    assert_eq!(
        stats(&runner, bear),
        (Some(1), Some(1)),
        "quatro do defensor"
    );
}

const GUARD_DOGS: &str = "{2}{W}, {T}: Choose a permanent you control. Prevent all combat damage target creature would deal this turn if it shares a color with that permanent.";

/// CR 608.2d + CR 105.2: só a criatura é alvo; sem uma permanente minha da mesma cor, nada é
/// prevenido.
#[test]
fn guard_dogs_need_a_shared_color() {
    for (chosen, prevented) in [(ManaColor::Red, true), (ManaColor::Blue, false)] {
        let mut scenario = game();
        let dogs = scenario
            .add_creature_from_oracle(P0, "Guard Dogs", 2, 2, GUARD_DOGS)
            .id();
        let attacker = scenario
            .add_creature(P1, "Red Ogre", 3, 3)
            .with_color(vec![ManaColor::Red])
            .id();
        scenario
            .add_creature(P0, "Quiet Friend", 1, 1)
            .with_color(vec![chosen]);
        let mut runner = scenario.build();
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
            |_| None,
        );
        give(&mut runner, P0, pool(ManaType::White, 3));
        assert!(activate(&mut runner, dogs, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(attacker)),
            _ => None,
        });
        to_attack(&mut runner, P1);
        attack(
            &mut runner,
            vec![(
                attacker,
                engine::types::attack_target::AttackTarget::Player(P0),
            )],
        );
        let life = runner.life(P0);
        play_until(
            &mut runner,
            |runner| runner.state().phase == Phase::PostCombatMain,
            |_| None,
        );
        assert_eq!(runner.life(P0), life - if prevented { 0 } else { 3 });
    }
}

const FALLING_TIMBER: &str = "Kicker—Sacrifice a land. (You may sacrifice a land in addition to any other costs as you cast this spell.)\nPrevent all combat damage target creature would deal this turn. If this spell was kicked, prevent all combat damage another target creature would deal this turn.";

/// CR 702.33g: o segundo alvo só existe se a mágica foi reforçada.
#[test]
fn falling_timber_holds_back_a_second_creature_when_kicked() {
    for kicked in [false, true] {
        let mut scenario = game();
        let attackers = [
            scenario.add_vanilla(P0, 2, 2),
            scenario.add_vanilla(P0, 3, 3),
            scenario.add_vanilla(P0, 4, 4),
        ];
        let forest = scenario.add_basic_land(P0, ManaColor::Green);
        let timber = scenario
            .add_spell_to_hand(P0, "Falling Timber", true)
            .from_oracle_text_with_keywords(&["kicker"], FALLING_TIMBER)
            .with_mana_cost(free())
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, timber);
        let mut aimed = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => Some(GameAction::DecideOptionalCost {
                index: usize::from(!kicked),
            }),
            WaitingFor::TargetSelection { .. } => {
                aimed += 1;
                Some(target(attackers[aimed - 1]))
            }
            WaitingFor::PayCost { .. } => Some(GameAction::SelectCards {
                cards: vec![forest],
            }),
            _ => None,
        });
        assert_eq!(aimed, if kicked { 2 } else { 1 });
        to_attack(&mut runner, P0);
        attack(
            &mut runner,
            attackers
                .map(|id| (id, engine::types::attack_target::AttackTarget::Player(P1)))
                .to_vec(),
        );
        let life = runner.life(P1);
        play_until(
            &mut runner,
            |runner| runner.state().phase == Phase::PostCombatMain,
            |_| None,
        );
        assert_eq!(runner.life(P1), life - if kicked { 4 } else { 7 });
    }
}
