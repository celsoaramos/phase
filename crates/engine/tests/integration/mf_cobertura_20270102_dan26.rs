//! Cartas antigas: mana de símbolo híbrido, lava na pilha, ataque aos campos e a muralha que
//! devolve os mortos.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{ManaChoice, WaitingFor};
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, at, blocked_combat, cast, give, libraries, play_until, pool, settle, tapped, target,
    zone, P2,
};

fn game() -> GameScenario {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario
}

fn hybrid(shard: ManaCostShard) -> ManaCost {
    ManaCost::Cost {
        shards: vec![shard],
        generic: 1,
    }
}

const SOUTHPORT_KEEP: &str = "{T}: Add {C}.\nHybrid Work — {T}: Choose a hybrid symbol on a permanent you control. Add one mana of each of its colors.\nMitzy's Might — {5}: Southport Keep becomes a 4/4 red Dragon creature with flying and vigilance until end of turn. It's still a land.";

/// CR 107.4e + CR 605.1a: uma mana de cada cor do símbolo escolhido entre os das suas
/// permanentes; os dos outros não servem, e sem símbolo híbrido nada vem.
#[test]
fn southport_keep_adds_the_colors_of_a_hybrid_symbol() {
    for (mine, added) in [
        (vec![], vec![]),
        (
            vec![ManaCostShard::GreenWhite],
            vec![ManaType::White, ManaType::Green],
        ),
        (
            vec![ManaCostShard::GreenWhite, ManaCostShard::BlueRed],
            vec![ManaType::Blue, ManaType::Red],
        ),
        (vec![ManaCostShard::TwoBlack], vec![ManaType::Black]),
        (vec![ManaCostShard::PhyrexianBlack], vec![]),
    ] {
        let mut scenario = game();
        let keep = scenario
            .add_land_from_oracle(P0, "Southport Keep", SOUTHPORT_KEEP)
            .id();
        for shard in &mine {
            scenario
                .add_creature(P0, "Quiet Guild", 2, 2)
                .with_mana_cost(hybrid(*shard));
        }
        scenario
            .add_creature(P1, "Other Guild", 2, 2)
            .with_mana_cost(hybrid(ManaCostShard::BlackRed));
        let mut runner = scenario.build();
        activate(&mut runner, keep, 1);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseManaColor { .. } => Some(GameAction::ChooseManaColor {
                choice: ManaChoice::Combination(added.clone()),
                count: 1,
            }),
            _ => None,
        });
        let mana = &runner.state().players[0].mana_pool;
        assert_eq!(mana.total(), added.len(), "{mine:?}");
        for color in added {
            assert_eq!(mana.count_color(color), 1, "{mine:?}");
        }
    }
}

/// CR 205.1b: continua sendo um terreno enquanto é Dragão.
#[test]
fn southport_keep_wakes_as_a_dragon() {
    let mut scenario = game();
    let keep = scenario
        .add_land_from_oracle(P0, "Southport Keep", SOUTHPORT_KEEP)
        .id();
    let mut runner = scenario.build();
    give(&mut runner, P0, pool(ManaType::Green, 5));
    assert!(activate(&mut runner, keep, 2));
    settle(&mut runner, |_| None);
    let dragon = &runner.state().objects[&keep];
    assert_eq!((dragon.power, dragon.toughness), (Some(4), Some(4)));
    for kind in [CoreType::Land, CoreType::Creature] {
        assert!(dragon.card_types.core_types.contains(&kind));
    }
}

const TORRENT_OF_LAVA: &str = "Torrent of Lava deals X damage to each creature without flying.\nAs long as Torrent of Lava is on the stack, each creature has \"{T}: Prevent the next 1 damage that would be dealt to this creature by Torrent of Lava this turn.\"";

/// CR 113.6 + CR 201.5a: só com a Torrent na pilha as criaturas têm a habilidade, e o escudo só
/// serve contra ela.
#[test]
fn torrent_of_lava_can_be_dodged_while_it_waits() {
    let mut scenario = game();
    scenario.with_mana_pool(P0, pool(ManaType::Red, 4));
    let torrent = scenario
        .add_spell_to_hand_from_oracle(P0, "Torrent of Lava", false, TORRENT_OF_LAVA)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Red, ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Plain Bolt",
            true,
            "Plain Bolt deals 1 damage to target creature.",
        )
        .id();
    let dodger = scenario.add_vanilla(P1, 2, 9);
    let other = scenario.add_vanilla(P2, 2, 9);
    let flier = scenario.add_creature(P1, "Quiet Bird", 1, 9).flying().id();
    let mut runner = scenario.build();
    assert!(runner.state().objects[&dodger].abilities.is_empty());
    cast(&mut runner, torrent);
    play_until(
        &mut runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        |runner| {
            matches!(runner.state().waiting_for, WaitingFor::ChooseXValue { .. })
                .then_some(GameAction::ChooseX { value: 2 })
        },
    );
    play_until(
        &mut runner,
        |runner| runner.state().priority_player == P1,
        |_| None,
    );
    assert!(activate(&mut runner, dodger, 0));
    // Responde ao escudo depois de ele resolver: o dano do raio não é da Torrent.
    play_until(
        &mut runner,
        |runner| runner.state().stack.len() == 1 && runner.state().priority_player == P0,
        |_| None,
    );
    cast(&mut runner, bolt);
    settle(&mut runner, |runner| {
        matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        )
        .then(|| target(dodger))
    });
    let marked = |id| runner.state().objects[&id].damage_marked;
    assert_eq!((marked(dodger), marked(other), marked(flier)), (2, 2, 0));
    assert!(
        runner.state().objects[&other].abilities.is_empty(),
        "a Torrent saiu da pilha"
    );
}

const RAIDING_PARTY: &str = "This enchantment can't be the target of white spells or abilities from white sources.\nSacrifice an Orc: Each player may tap any number of untapped white creatures they control. For each creature tapped this way, that player chooses up to two Plains. Then destroy all Plains that weren't chosen this way by any player.";

/// CR 101.4 + CR 608.2c: cada criatura branca virada salva até duas Planícies, de quem for; as
/// que ninguém escolheu são destruídas, e os outros terrenos ficam.
#[test]
fn raiding_party_burns_the_plains_nobody_saves() {
    for taps in [0, 1] {
        let mut scenario = game();
        let raid = scenario
            .add_enchantment_from_oracle(P0, "Raiding Party", RAIDING_PARTY)
            .id();
        let orc = scenario
            .add_creature(P0, "Quiet Orc", 1, 1)
            .with_subtypes(vec!["Orc"])
            .id();
        let knight = scenario
            .add_creature(P1, "White Knight", 2, 2)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::White],
                generic: 0,
            })
            .id();
        let mine = scenario.add_basic_land(P0, ManaColor::White);
        let forest = scenario.add_basic_land(P0, ManaColor::Green);
        let theirs: Vec<_> = (0..3)
            .map(|_| scenario.add_basic_land(P1, ManaColor::White))
            .collect();
        let mut runner = scenario.build();
        assert!(activate(&mut runner, raid, 0));
        let mut asked = vec![];
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::PayCost { choices, .. } => Some(GameAction::SelectCards {
                cards: vec![choices[0]],
            }),
            WaitingFor::ChooseObjectsSelection {
                player,
                eligible,
                max,
                ..
            } => {
                assert_eq!(*player, P1, "só quem tem criatura branca responde");
                asked.push((eligible.len(), *max));
                let picks = if asked.len() == 1 {
                    vec![knight].into_iter().take(taps).collect()
                } else {
                    vec![theirs[0], mine]
                };
                Some(GameAction::SelectTargets {
                    targets: picks.into_iter().map(TargetRef::Object).collect(),
                })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, orc), Zone::Graveyard);
        let wanted = if taps == 1 {
            vec![(1, Some(1)), (4, Some(2))]
        } else {
            vec![(1, Some(1))]
        };
        assert_eq!(asked, wanted);
        assert_eq!(tapped(&runner, knight), taps == 1);
        for (land, saved) in [
            (mine, taps == 1),
            (theirs[0], taps == 1),
            (theirs[1], false),
            (theirs[2], false),
            (forest, true),
        ] {
            assert_eq!(zone(&runner, land) == Zone::Battlefield, saved, "{taps}");
        }
    }
}

/// CR 608.2c: morre o que a muralha bloqueou no turno, e para cada morta volta uma carta de
/// criatura do cemitério de quem atacou, sob o controle do dono; as não bloqueadas ficam.
#[test]
fn glyph_of_reincarnation_trades_the_blocked_for_the_dead() {
    let mut scenario = game();
    let attackers = [
        scenario.add_vanilla(P0, 2, 9),
        scenario.add_vanilla(P0, 1, 9),
    ];
    let wall = scenario
        .add_creature(P1, "Plain Wall", 0, 9)
        .with_subtypes(vec!["Wall"])
        .id();
    let old = scenario
        .add_creature_to_graveyard(P0, "Old Hero", 4, 4)
        .id();
    let foreign = scenario
        .add_creature_to_graveyard(P1, "Other Hero", 5, 5)
        .id();
    let glyph = scenario.add_spell_to_hand_from_oracle(P1, "Glyph of Reincarnation", true, "Cast this spell only after combat.\nDestroy all creatures that were blocked by target Wall this turn. They can't be regenerated. For each creature that died this way, put a creature card from the graveyard of the player who controlled that creature the last time it became blocked by that Wall onto the battlefield under its owner's control.").id();
    let mut runner = scenario.build();
    blocked_combat(&mut runner, &attackers, vec![(wall, attackers[0])]);
    play_until(
        &mut runner,
        |runner| at(P0, Phase::PostCombatMain)(runner) && runner.state().priority_player == P1,
        |_| None,
    );
    cast(&mut runner, glyph);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(target(wall)),
        WaitingFor::EffectZoneChoice { player, cards, .. } => {
            assert_eq!(*player, P1);
            assert!(cards.contains(&attackers[0]) && !cards.contains(&foreign));
            Some(GameAction::SelectCards { cards: vec![old] })
        }
        _ => None,
    });
    assert_eq!(zone(&runner, attackers[0]), Zone::Graveyard);
    assert_eq!(zone(&runner, attackers[1]), Zone::Battlefield);
    assert_eq!(zone(&runner, old), Zone::Battlefield);
    assert_eq!(runner.state().objects[&old].controller, P0);
}
