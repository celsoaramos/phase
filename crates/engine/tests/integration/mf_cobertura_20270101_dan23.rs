//! Cartas antigas: custos que outra carta encarece, dano contado por fonte e escudos.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CombatDamageAssignmentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, at, attack, blocked_combat, cast, colorless, give, libraries, play_until, pool,
    settle, tapped, target, to_attack, zone, P2,
};

fn game() -> GameScenario {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario
}

fn aim(at: ObjectId) -> impl FnMut(&GameRunner) -> Option<GameAction> {
    move |runner| {
        matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        )
        .then(|| target(at))
    }
}

fn damage(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

/// CR 118.7 + CR 702.37b: a metamorfose de qualquer jogador custa {2} a mais; o disfarce, não.
#[test]
fn exiled_doomsayer_raises_morph_costs_only() {
    for (keyword, text) in [("Morph", "Morph {1}"), ("Disguise", "Disguise {1}")] {
        for doomsayer in [true, false] {
            let mut scenario = game();
            if doomsayer {
                scenario.add_creature_from_oracle(
                    P1,
                    "Exiled Doomsayer",
                    1,
                    2,
                    "All morph costs cost {2} more. (This doesn't affect the cost to cast creature spells face down.)",
                );
            }
            let hidden = scenario
                .add_creature_to_hand(P0, "Hidden Brute", 3, 3)
                .from_oracle_text_with_keywords(&[keyword], text)
                .id();
            let mut runner = scenario.build();
            give(&mut runner, P0, colorless(3));
            let card_id = runner.state().objects[&hidden].card_id;
            runner
                .act(GameAction::PlayFaceDown {
                    object_id: hidden,
                    card_id,
                })
                .expect("virada para baixo por {3}");
            settle(&mut runner, |_| None);
            let extra = if doomsayer && keyword == "Morph" {
                2
            } else {
                0
            };
            let turn_up = GameAction::TurnFaceUp {
                object_id: hidden,
                x: 0,
            };
            give(&mut runner, P0, colorless(1));
            if extra > 0 {
                assert!(runner.act(turn_up.clone()).is_err());
                give(&mut runner, P0, colorless(extra));
            }
            runner.act(turn_up).expect("paga a metamorfose");
            assert!(!runner.state().objects[&hidden].face_down);
            assert!(runner.state().players[0].mana_pool.total() == 0);
        }
    }
}

/// CR 118.8 + CR 602.2b: cada ativação de um Rebelde que não é ficha sacrifica um terreno de
/// quem ativa; sem terreno, não há ativação. As outras criaturas não pagam nada a mais.
#[test]
fn brutal_suppression_taxes_rebel_abilities_with_a_land() {
    for (subtype, lands, works, left) in [
        ("Rebel", 1, true, 0),
        ("Rebel", 0, false, 0),
        ("Bear", 1, true, 1),
    ] {
        let mut scenario = game();
        scenario.add_enchantment_from_oracle(
            P1,
            "Brutal Suppression",
            "Activated abilities of nontoken Rebels cost an additional \"Sacrifice a land\" to activate.",
        );
        let healer = scenario
            .add_creature_from_oracle(P0, "Camp Healer", 1, 1, "{1}: You gain 1 life.")
            .with_subtypes(vec![subtype])
            .id();
        let lands: Vec<_> = (0..lands)
            .map(|_| scenario.add_basic_land(P0, ManaColor::Green))
            .collect();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(1));
        let before = runner.state().players[0].life;
        assert_eq!(activate(&mut runner, healer, 0), works, "{subtype}");
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::PayCost { choices, .. } => Some(GameAction::SelectCards {
                cards: vec![choices[0]],
            }),
            _ => None,
        });
        let gained = runner.state().players[0].life - before;
        assert_eq!(gained, i32::from(works), "{subtype}");
        let kept = lands
            .iter()
            .filter(|land| zone(&runner, **land) == Zone::Battlefield)
            .count();
        assert_eq!(kept, left, "{subtype}");
    }
}

/// CR 510.1c: sem bloqueio, o dano todo vai para o jogador ou para uma criatura dele; bloqueado,
/// não há essa escolha.
#[test]
fn cunning_giant_unblocked_may_hit_a_creature_instead() {
    for (blocked, at_creature) in [(false, true), (false, false), (true, false)] {
        let mut scenario = game();
        let giant = scenario
            .add_creature_from_oracle(P0, "Cunning Giant", 4, 4, "If this creature is unblocked, you may have it assign its combat damage to a creature defending player controls.")
            .id();
        let bear = scenario.add_vanilla(P1, 1, 9);
        let other = scenario.add_vanilla(P1, 1, 9);
        let stranger = scenario.add_vanilla(P2, 1, 9);
        let mut runner = scenario.build();
        let life = runner.state().players[1].life;
        if blocked {
            blocked_combat(&mut runner, &[giant], vec![(bear, giant)]);
        } else {
            to_attack(&mut runner, P0);
            attack(&mut runner, vec![(giant, AttackTarget::Player(P1))]);
        }
        let mut asked = false;
        play_until(
            &mut runner,
            at(P0, Phase::PostCombatMain),
            |runner| match &runner.state().waiting_for {
                WaitingFor::AssignCombatDamage {
                    player, blockers, ..
                } => {
                    assert_eq!(*player, P0);
                    let offered: Vec<_> = blockers.iter().map(|slot| slot.blocker_id).collect();
                    assert!(offered.contains(&other) && !offered.contains(&stranger));
                    asked = true;
                    Some(GameAction::AssignCombatDamage {
                        mode: if at_creature {
                            CombatDamageAssignmentMode::Normal
                        } else {
                            CombatDamageAssignmentMode::AsThoughUnblocked
                        },
                        assignments: if at_creature {
                            vec![(other, 4)]
                        } else {
                            vec![]
                        },
                        trample_damage: 0,
                        controller_damage: 0,
                    })
                }
                _ => None,
            },
        );
        assert_eq!(asked, !blocked);
        assert_eq!(damage(&runner, other), if at_creature { 4 } else { 0 });
        assert_eq!(damage(&runner, bear), if blocked { 4 } else { 0 });
        let lost = life - runner.state().players[1].life;
        assert_eq!(lost, if blocked || at_creature { 0 } else { 4 });
    }
}

/// CR 704.5g: dano somado de várias fontes não a destrói; o de uma fonte só, sim.
#[test]
fn ogre_enforcer_dies_only_to_one_big_source() {
    for (hits, dies) in [(vec![3, 3], false), (vec![1, 4], true), (vec![4], true)] {
        let mut scenario = game();
        let ogre = scenario
            .add_creature_from_oracle(P1, "Ogre Enforcer", 4, 4, "This creature can't be destroyed by lethal damage unless lethal damage dealt by a single source is marked on it.")
            .id();
        let bolts: Vec<_> = hits
            .iter()
            .map(|amount| {
                scenario
                    .add_spell_to_hand_from_oracle(
                        P0,
                        "Small Bolt",
                        true,
                        &format!("This spell deals {amount} damage to target creature."),
                    )
                    .id()
            })
            .collect();
        let mut runner = scenario.build();
        for bolt in bolts {
            cast(&mut runner, bolt);
            settle(&mut runner, aim(ogre));
        }
        assert_eq!(zone(&runner, ogre) == Zone::Graveyard, dies, "{hits:?}");
    }
}

/// CR 701.19c: a criatura que ele feriu neste turno morre mesmo com o escudo de regeneração; sem
/// a habilidade, ou ferida por outra criatura, ela se regenera.
#[test]
fn bone_shaman_keeps_what_it_hurt_from_regenerating() {
    for (ability, by_shaman) in [(true, true), (false, true), (true, false)] {
        let mut scenario = game();
        let shaman = scenario
            .add_creature_from_oracle(P0, "Bone Shaman", 3, 3, "{B}: Until end of turn, this creature gains \"Creatures dealt damage by this creature this turn can't be regenerated this turn.\"")
            .id();
        let friend = scenario.add_vanilla(P0, 3, 3);
        let troll = scenario
            .add_creature_from_oracle(P1, "Small Troll", 1, 2, "{B}: Regenerate this creature.")
            .id();
        let mut runner = scenario.build();
        let fighter = if by_shaman { shaman } else { friend };
        blocked_combat(&mut runner, &[fighter], vec![(troll, fighter)]);
        if ability {
            give(&mut runner, P0, pool(ManaType::Black, 1));
            assert!(activate(&mut runner, shaman, 0));
        }
        runner.act(GameAction::PassPriority).expect("passa");
        give(&mut runner, P1, pool(ManaType::Black, 1));
        assert!(activate(&mut runner, troll, 0));
        play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
        let dies = ability && by_shaman;
        assert_eq!(zone(&runner, troll) == Zone::Graveyard, dies);
        assert!(dies || tapped(&runner, troll));
    }
}

const SWEEP: &str = "This spell deals 2 damage to each creature.";

/// CR 615.1: só o dano causado por uma mágica ou habilidade que mira a criatura é prevenido.
#[test]
fn silhouette_stops_only_what_targets_the_creature() {
    let mut scenario = game();
    let silhouette = scenario
        .add_spell_to_hand_from_oracle(P0, "Silhouette", true, "Choose target creature. If a spell or ability that targets that creature would cause a source to deal damage to that creature this turn, prevent that damage.")
        .id();
    let bolts: Vec<_> = (0..2)
        .map(|_| {
            scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    "Small Bolt",
                    true,
                    "This spell deals 3 damage to target creature.",
                )
                .id()
        })
        .collect();
    let sweep = scenario
        .add_spell_to_hand_from_oracle(P0, "Small Sweep", true, SWEEP)
        .id();
    let safe = scenario.add_vanilla(P1, 1, 9);
    let other = scenario.add_vanilla(P1, 1, 9);
    let mut runner = scenario.build();
    cast(&mut runner, silhouette);
    settle(&mut runner, aim(safe));
    for (bolt, at) in bolts.into_iter().zip([safe, other]) {
        cast(&mut runner, bolt);
        settle(&mut runner, aim(at));
    }
    assert_eq!((damage(&runner, safe), damage(&runner, other)), (0, 3));
    cast(&mut runner, sweep);
    settle(&mut runner, |_| None);
    assert_eq!((damage(&runner, safe), damage(&runner, other)), (2, 5));
}

/// CR 615.7: a criatura alvo e cada outra da mesma cor ganham um escudo próprio de 1.
#[test]
fn wojek_apothecary_shields_every_creature_of_the_color() {
    let mut scenario = game();
    let apothecary = scenario
        .add_creature_from_oracle(P0, "Wojek Apothecary", 1, 9, "Radiance — {T}: Prevent the next 1 damage that would be dealt to target creature and each other creature that shares a color with it this turn.")
        .with_color(vec![ManaColor::White])
        .id();
    let sweep = scenario
        .add_spell_to_hand_from_oracle(P0, "Small Sweep", true, SWEEP)
        .id();
    let colored = |scenario: &mut GameScenario, player, color| {
        scenario
            .add_creature(player, "Colored Bear", 1, 9)
            .with_color(vec![color])
            .id()
    };
    let chosen = colored(&mut scenario, P1, ManaColor::Red);
    let same = colored(&mut scenario, P2, ManaColor::Red);
    let green = colored(&mut scenario, P2, ManaColor::Green);
    let mut runner = scenario.build();
    assert!(activate(&mut runner, apothecary, 0));
    settle(&mut runner, aim(chosen));
    cast(&mut runner, sweep);
    settle(&mut runner, |_| None);
    for (creature, marked) in [(chosen, 1), (same, 1), (green, 2), (apothecary, 2)] {
        assert_eq!(damage(&runner, creature), marked);
    }
}

/// CR 106.12b: a Planície alvo passa a dar mana incolor, também nos turnos seguintes; a outra
/// continua dando branca.
#[test]
fn quarum_trench_gnomes_drain_the_white_out_of_a_plains() {
    let mut scenario = game();
    let gnomes = scenario
        .add_creature_from_oracle(P0, "Quarum Trench Gnomes", 1, 1, "{T}: If target Plains is tapped for mana, it produces colorless mana instead of white mana. (This effect lasts indefinitely.)")
        .id();
    let drained = scenario.add_basic_land(P1, ManaColor::White);
    let plains = scenario.add_basic_land(P1, ManaColor::White);
    let mut runner = scenario.build();
    assert!(activate(&mut runner, gnomes, 0));
    settle(&mut runner, aim(drained));
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    for (land, color) in [(drained, ManaType::Colorless), (plains, ManaType::White)] {
        let (_, _, by_object) = engine::ai_support::legal_actions_full(runner.state());
        let tap = by_object[&land]
            .iter()
            .find(|action| matches!(action, GameAction::TapLandForMana { .. }))
            .expect("oferece virar o terreno")
            .clone();
        runner.act(tap).expect("vira o terreno");
        let given = runner.state().players[1]
            .mana_pool
            .units()
            .last()
            .map(|unit| unit.color);
        assert_eq!(given, Some(color));
    }
}
