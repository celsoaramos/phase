//! Terceira fase de cartas: exigências de ataque, trocas de alvo, pagamentos antes de uma etapa.

use engine::game::combat::AttackTarget;
use engine::game::game_object::BackFaceData;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::{CardType, CoreType, Supertype};
use engine::types::counter::CounterType;
use engine::types::format::FormatConfig;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaType, ManaUnit};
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

fn colorless(amount: usize) -> Vec<ManaUnit> {
    pool(ManaType::Colorless, amount)
}

fn pool(color: ManaType, amount: usize) -> Vec<ManaUnit> {
    (0..amount)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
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

fn activate(runner: &mut GameRunner, source: ObjectId, index: usize) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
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

fn give(runner: &mut GameRunner, player: PlayerId, mana: Vec<ManaUnit>) {
    for unit in mana {
        runner.state_mut().players[usize::from(player.0)]
            .mana_pool
            .add(unit);
    }
}

/// Uma cópia da partida, para testar uma jogada sem fazê-la.
fn copied(runner: &GameRunner) -> GameRunner {
    GameRunner::from_state(runner.state().clone())
}

fn target(id: ObjectId) -> GameAction {
    GameAction::ChooseTarget {
        target: Some(TargetRef::Object(id)),
    }
}

fn target_player(player: PlayerId) -> GameAction {
    GameAction::ChooseTarget {
        target: Some(TargetRef::Player(player)),
    }
}

fn tapped(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].tapped
}

fn offered(runner: &GameRunner, wanted: impl Fn(&GameAction) -> bool) -> Option<GameAction> {
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(wanted)
}

// ---------------------------------------------------------------------------
// "Se esta criatura atacar, todas … atacam se puderem"
// ---------------------------------------------------------------------------

/// CR 508.1d: só o ataque da própria Viashino Bey obriga as outras; um ataque sem ela não.
#[test]
fn viashino_bey_attacking_drags_the_whole_team() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let bey = scenario
        .add_creature_from_oracle(
            P0,
            "Viashino Bey",
            4,
            3,
            "If this creature attacks, all creatures you control attack if able.",
        )
        .id();
    let bear = scenario.add_vanilla(P0, 2, 2);
    let ox = scenario.add_vanilla(P0, 1, 4);
    let mut runner = scenario.build();
    to_attack(&mut runner, P0);
    let declare = |attacks: Vec<(ObjectId, AttackTarget)>| GameAction::DeclareAttackers {
        attacks,
        bands: vec![],
    };
    let at_p1 = AttackTarget::Player(P1);
    let at_p2 = AttackTarget::Player(P2);
    assert!(copied(&runner).act(declare(vec![(bear, at_p1)])).is_ok());
    assert!(copied(&runner).act(declare(vec![])).is_ok());
    assert!(copied(&runner).act(declare(vec![(bey, at_p1)])).is_err());
    assert!(copied(&runner)
        .act(declare(vec![(bey, at_p1), (bear, at_p2)]))
        .is_err());
    attack(&mut runner, vec![(bey, at_p1), (bear, at_p2), (ox, at_p2)]);
}

/// CR 508.1d + CR 509.1c: com uma marcada atacando, as marcadas de quem ataca atacam e as do
/// defensor bloqueiam essa criatura; as não marcadas ficam livres.
#[test]
fn magnetic_web_pulls_marked_creatures_into_attack_and_block() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_artifact_from_oracle(
        P2,
        "Magnetic Web",
        "If a creature with a magnet counter on it attacks, all creatures with magnet counters on them attack if able.\nWhenever a creature with a magnet counter on it attacks, all creatures with magnet counters on them block that creature this turn if able.\n{1}, {T}: Put a magnet counter on target creature.",
    );
    let magnet = CounterType::Generic("magnet".to_string());
    let first = scenario.add_vanilla(P0, 2, 2);
    let second = scenario.add_vanilla(P0, 2, 2);
    let free = scenario.add_vanilla(P0, 2, 2);
    let marked_blocker = scenario.add_vanilla(P1, 1, 5);
    let free_blocker = scenario.add_vanilla(P1, 1, 5);
    for id in [first, second, marked_blocker] {
        scenario.with_counter(id, magnet.clone(), 1);
    }
    let mut runner = scenario.build();
    to_attack(&mut runner, P0);
    let at_p1 = AttackTarget::Player(P1);
    let declare = |attacks: Vec<(ObjectId, AttackTarget)>| GameAction::DeclareAttackers {
        attacks,
        bands: vec![],
    };
    assert!(copied(&runner).act(declare(vec![(free, at_p1)])).is_ok());
    assert!(copied(&runner).act(declare(vec![(first, at_p1)])).is_err());
    attack(&mut runner, vec![(first, at_p1), (second, at_p1)]);
    play_until(
        &mut runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::DeclareBlockers { player, .. } if player == P1),
        |_| None,
    );
    let block =
        |assignments: Vec<(ObjectId, ObjectId)>| GameAction::DeclareBlockers { assignments };
    assert!(copied(&runner).act(block(vec![])).is_err());
    assert!(copied(&runner)
        .act(block(vec![(free_blocker, first)]))
        .is_err());
    runner
        .act(block(vec![(marked_blocker, second)]))
        .expect("blocks one of them");
}

// ---------------------------------------------------------------------------
// Desvirar e virar ao mesmo tempo
// ---------------------------------------------------------------------------

/// CR 608.2c: cada criatura troca de estado uma vez só.
#[test]
fn breaking_wave_swaps_every_creature_once() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let wave = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Breaking Wave",
            false,
            "You may cast this spell as though it had flash if you pay {2} more to cast it.\nSimultaneously untap all tapped creatures and tap all untapped creatures.",
        )
        .id();
    let up = scenario.add_vanilla(P1, 2, 2);
    let down = scenario.add_vanilla(P2, 2, 2);
    let mine = scenario.add_vanilla(P0, 2, 2);
    let land = scenario.add_basic_land(P1, ManaColor::Green);
    let mut runner = scenario.build();
    for id in [down, mine] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    cast(&mut runner, wave);
    settle(&mut runner, |_| None);
    assert!(tapped(&runner, up));
    assert!(!tapped(&runner, down));
    assert!(!tapped(&runner, mine));
    assert!(!tapped(&runner, land));
}

/// A mesma troca na manutenção de cada jogador, só com as permanentes dele.
#[test]
fn sands_of_time_swaps_the_upkeep_players_permanents_once() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_artifact_from_oracle(
        P0,
        "Sands of Time",
        "Each player skips their untap step.\nAt the beginning of each player's upkeep, that player simultaneously untaps each tapped artifact, creature, and land they control and taps each untapped artifact, creature, and land they control.",
    );
    let up = scenario.add_vanilla(P1, 2, 2);
    let down = scenario.add_basic_land(P1, ManaColor::Green);
    let other = scenario.add_vanilla(P2, 2, 2);
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&down).unwrap().tapped = true;
    play_until(&mut runner, at(P1, Phase::Draw), |_| None);
    assert!(tapped(&runner, up));
    assert!(!tapped(&runner, down));
    assert!(!tapped(&runner, other));
}

// ---------------------------------------------------------------------------
// Trocar o único alvo
// ---------------------------------------------------------------------------

const BOLT: &str = "This spell deals 3 damage to any target.";

fn bolt_at(runner: &mut GameRunner, bolt: ObjectId, aim: GameAction) {
    cast(runner, bolt);
    runner.act(aim).expect("bolt's target");
}

/// CR 115.7a: a mágica passa de uma criatura para outra; contra um alvo jogador nada muda.
#[test]
fn meddle_moves_a_spell_from_one_creature_to_another() {
    for at_creature in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let bolt = scenario
            .add_spell_to_hand_from_oracle(P0, "Small Bolt", true, BOLT)
            .id();
        let meddle = scenario.add_spell_to_hand_from_oracle(P0, "Meddle", true, "If target spell has only one target and that target is a creature, change that spell's target to another creature.").id();
        let first = scenario.add_vanilla(P1, 2, 2);
        let second = scenario.add_vanilla(P2, 2, 2);
        let mut runner = scenario.build();
        bolt_at(
            &mut runner,
            bolt,
            if at_creature {
                target(first)
            } else {
                target_player(P1)
            },
        );
        cast(&mut runner, meddle);
        let mut asked = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(bolt)),
            WaitingFor::RetargetChoice { .. } => {
                asked += 1;
                Some(GameAction::RetargetSpell {
                    new_targets: vec![Some(TargetRef::Object(second))],
                })
            }
            _ => None,
        });
        assert_eq!(asked, usize::from(at_creature));
        assert_eq!(zone(&runner, first), Zone::Battlefield);
        if at_creature {
            assert_eq!(zone(&runner, second), Zone::Graveyard);
        } else {
            assert_eq!(runner.life(P1), 17);
        }
    }
}

/// Só um X igual ao dobro do valor de mana da mágica a alcança, e ela vai para outro jogador.
#[test]
fn reflecting_mirror_pays_twice_the_spells_mana_value() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Small Bolt", true, BOLT)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mirror = scenario.add_artifact_from_oracle(P1, "Reflecting Mirror", "{X}, {T}: Change the target of target spell with a single target if that target is you. The new target must be a player. X is twice the mana value of that spell.").id();
    let bear = scenario.add_vanilla(P2, 2, 2);
    let mut runner = scenario.build();
    give(&mut runner, P0, colorless(2));
    give(&mut runner, P1, colorless(6));
    bolt_at(&mut runner, bolt, target_player(P1));
    runner.act(GameAction::PassPriority).expect("passes");
    assert!(activate(&mut runner, mirror, 0));
    let mut retargeted = false;
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 4 }),
        WaitingFor::TargetSelection { .. } => Some(target(bolt)),
        WaitingFor::RetargetChoice {
            legal_new_targets, ..
        } => {
            assert!(!legal_new_targets.contains(&TargetRef::Object(bear)));
            retargeted = true;
            Some(GameAction::RetargetSpell {
                new_targets: vec![Some(TargetRef::Player(P2))],
            })
        }
        _ => None,
    });
    assert!(retargeted);
    assert_eq!((runner.life(P1), runner.life(P2)), (20, 17));
}

/// CR 115.7a: o sacrifício troca os alvos de uma mágica instantânea ou feitiço.
#[test]
fn goblin_flectomancer_changes_the_targets_of_a_spell() {
    for accept in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let bolt = scenario
            .add_spell_to_hand_from_oracle(P0, "Small Bolt", true, BOLT)
            .id();
        let goblin = scenario
        .add_creature_from_oracle(
            P0,
            "Goblin Flectomancer",
            2,
            2,
            "Sacrifice this creature: You may change the targets of target instant or sorcery spell.",
        )
        .id();
        let mut runner = scenario.build();
        bolt_at(&mut runner, bolt, target_player(P1));
        assert!(activate(&mut runner, goblin, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(bolt)),
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept })
            }
            WaitingFor::RetargetChoice { .. } => Some(GameAction::RetargetSpell {
                new_targets: vec![Some(TargetRef::Player(P2))],
            }),
            _ => None,
        });
        assert_eq!(zone(&runner, goblin), Zone::Graveyard);
        let lives = if accept { (20, 17) } else { (17, 20) };
        assert_eq!((runner.life(P1), runner.life(P2)), lives);
    }
}

// ---------------------------------------------------------------------------
// A criatura encantada causa o dano fora do combate
// ---------------------------------------------------------------------------

/// CR 510.1a: a criatura encantada causa dano igual ao poder dela e não causa dano de combate.
#[test]
fn laccolith_rig_trades_combat_damage_for_a_shot() {
    for accept in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let attacker = scenario.add_vanilla(P0, 3, 3);
        let rig = scenario.add_enchantment_from_oracle(P0, "Laccolith Rig", "Enchant creature\nWhenever enchanted creature becomes blocked, you may have it deal damage equal to its power to target creature. If you do, the first creature assigns no combat damage this turn.").with_subtypes(vec!["Aura"]).id();
        let wall = scenario.add_vanilla(P1, 0, 3);
        let prey = scenario.add_vanilla(P2, 3, 3);
        let mut runner = scenario.build();
        engine::game::effects::attach::attach_to(runner.state_mut(), rig, attacker);
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(attacker, AttackTarget::Player(P1))]);
        play_until(
            &mut runner,
            at(P0, Phase::PostCombatMain),
            |runner| match &runner.state().waiting_for {
                WaitingFor::DeclareBlockers { .. } => Some(GameAction::DeclareBlockers {
                    assignments: vec![(wall, attacker)],
                }),
                WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                    Some(target(prey))
                }
                WaitingFor::OptionalEffectChoice { .. } => {
                    Some(GameAction::DecideOptionalEffect { accept })
                }
                _ => None,
            },
        );
        let (lives, dies) = if accept { (wall, prey) } else { (prey, wall) };
        assert_eq!(zone(&runner, lives), Zone::Battlefield);
        assert_eq!(zone(&runner, dies), Zone::Graveyard);
    }
}

/// Quem decide é o controlador da criatura encantada, que pode não ser o da Aura.
#[test]
fn farrels_mantle_asks_the_enchanted_creatures_controller() {
    for accept in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let attacker = scenario.add_vanilla(P0, 2, 2);
        let mantle = scenario.add_enchantment_from_oracle(P2, "Farrel's Mantle", "Enchant creature\nWhenever enchanted creature attacks and isn't blocked, its controller may have it deal damage equal to its power plus 2 to another target creature. If that player does, the attacking creature assigns no combat damage this turn.").with_subtypes(vec!["Aura"]).id();
        let prey = scenario.add_vanilla(P1, 4, 4);
        let mut runner = scenario.build();
        engine::game::effects::attach::attach_to(runner.state_mut(), mantle, attacker);
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(attacker, AttackTarget::Player(P1))]);
        let mut decided = None;
        play_until(
            &mut runner,
            at(P0, Phase::PostCombatMain),
            |runner| match &runner.state().waiting_for {
                WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                    assert!(offered(runner, |a| *a == target(attacker)).is_none());
                    Some(target(prey))
                }
                WaitingFor::OptionalEffectChoice { player, .. } => {
                    decided = Some(*player);
                    Some(GameAction::DecideOptionalEffect { accept })
                }
                _ => None,
            },
        );
        assert_eq!(decided, Some(P0));
        let prey_zone = if accept {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, prey), prey_zone);
        assert_eq!(runner.life(P1), if accept { 20 } else { 18 });
    }
}

// ---------------------------------------------------------------------------
// "… a menos que pague antes daquela etapa"
// ---------------------------------------------------------------------------

/// CR 116.2c: o jogador atingido pode pagar a qualquer hora com prioridade até a etapa começar;
/// pagando, o gatilho atrasado não dispara. Os outros jogadores não recebem a oferta.
#[test]
fn glass_asp_nafs_asp_and_sabertooth_cobra_can_be_paid_off_before_the_step() {
    let cards = [
        ("Glass Asp", 2, 1, "Whenever this creature deals combat damage to a player, that player loses 2 life at the beginning of their next draw step unless they pay {2} before that step.", 2, 2, 0),
        ("Nafs Asp", 1, 1, "Whenever this creature deals damage to a player, that player loses 1 life at the beginning of their next draw step unless they pay {1} before that draw step.", 1, 1, 0),
        ("Sabertooth Cobra", 2, 2, "Whenever this creature deals damage to a player, that player gets a poison counter. The player gets another poison counter at the beginning of their next upkeep unless they pay {2} before that step.", 2, 0, 1),
    ];
    for (name, power, toughness, text, price, life, poison) in cards {
        for pays in [true, false] {
            let mut scenario = GameScenario::new_n_player(3, 7);
            scenario.at_phase(Phase::PreCombatMain);
            libraries(&mut scenario, &[P0, P1, P2]);
            let snake = scenario
                .add_creature_from_oracle(P0, name, power, toughness, text)
                .id();
            let mut runner = scenario.build();
            to_attack(&mut runner, P0);
            attack(&mut runner, vec![(snake, AttackTarget::Player(P1))]);
            let is_offer = |a: &GameAction| matches!(a, GameAction::EndContinuousEffect { .. });
            let mut paid = 0;
            play_until(
                &mut runner,
                |runner| {
                    quiet(runner)
                        && runner.state().active_player == P0
                        && runner.state().phase == Phase::PostCombatMain
                        && runner.state().priority_player == P1
                },
                |_| None,
            );
            give(&mut runner, P1, colorless(price));
            give(&mut runner, P0, colorless(price));
            if pays {
                let offer = offered(&runner, is_offer).expect("the hit player may pay");
                runner.act(offer).expect("pays");
                paid += 1;
                assert!(offered(&runner, is_offer).is_none(), "{name} once only");
            }
            runner.act(GameAction::PassPriority).expect("passes");
            assert_eq!(runner.state().priority_player, P2);
            give(&mut runner, P2, colorless(price));
            assert!(
                offered(&runner, is_offer).is_none(),
                "{name} not for others"
            );
            play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
            let hit = 20 - power;
            let unpaid = 1 - paid;
            assert_eq!(runner.life(P1), hit - life * unpaid, "{name} {pays}");
            let counters = runner.state().players[1].poison_counters;
            assert_eq!(counters as i32, poison * (1 + unpaid), "{name} {pays}");
            play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
            assert_eq!(runner.life(P1), hit - life * unpaid, "{name} {pays}");
        }
    }
}

// ---------------------------------------------------------------------------
// Cada um arruma o topo do outro
// ---------------------------------------------------------------------------

/// CR 701.20e: você arruma o grimório do oponente e ele arruma o seu.
#[test]
fn tahngarths_glare_lets_the_opponent_arrange_your_library() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let glare = scenario.add_spell_to_hand_from_oracle(P0, "Tahngarth's Glare", false, "Look at the top three cards of target opponent's library, then put them back in any order. That player looks at the top three cards of your library, then puts them back in any order.").id();
    let mut runner = scenario.build();
    let top = |runner: &GameRunner, player: PlayerId| -> Vec<ObjectId> {
        runner.state().players[usize::from(player.0)]
            .library
            .iter()
            .take(3)
            .copied()
            .collect()
    };
    let (mine, theirs) = (top(&runner, P0), top(&runner, P2));
    cast(&mut runner, glare);
    let mut lookers = vec![];
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(target_player(P2)),
        WaitingFor::DigChoice { player, cards, .. } => {
            lookers.push((*player, cards.clone()));
            Some(GameAction::SelectCards {
                cards: cards.iter().rev().copied().collect(),
            })
        }
        _ => None,
    });
    assert_eq!(lookers, [(P0, theirs.clone()), (P2, mine.clone())]);
    let reversed = |ids: &[ObjectId]| ids.iter().rev().copied().collect::<Vec<_>>();
    assert_eq!(top(&runner, P2), reversed(&theirs));
    assert_eq!(top(&runner, P0), reversed(&mine));
}

// ---------------------------------------------------------------------------
// Bloqueios
// ---------------------------------------------------------------------------

/// Se `assignments` é um bloqueio legal de P1; sem bloqueio possível, o jogo nem pergunta.
fn may_block(runner: &mut GameRunner, assignments: Vec<(ObjectId, ObjectId)>) -> bool {
    play_until(
        runner,
        |runner| {
            matches!(
                runner.state().waiting_for,
                WaitingFor::DeclareBlockers { player: P1, .. }
            ) || runner.state().phase == Phase::PostCombatMain
        },
        |_| None,
    );
    matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareBlockers { .. }
    ) && copied(runner)
        .act(GameAction::DeclareBlockers { assignments })
        .is_ok()
}

fn to_blocks(runner: &mut GameRunner, player: PlayerId) {
    play_until(
        runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::DeclareBlockers { player: p, .. } if p == player),
        |_| None,
    );
}

/// CR 509.1a: uma criatura a mais por Equipamento anexado.
#[test]
fn kembas_legion_blocks_one_more_for_each_equipment() {
    for equipped in 0..=2 {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let attackers: Vec<ObjectId> = (0..3).map(|_| scenario.add_vanilla(P0, 1, 1)).collect();
        let legion = scenario
            .add_creature_from_oracle(P1, "Kemba's Legion", 4, 6, "Vigilance\nThis creature can block an additional creature each combat for each Equipment attached to this creature.")
            .id();
        let swords: Vec<ObjectId> = (0..equipped)
            .map(|index| {
                scenario
                    .add_artifact_from_oracle(P1, &format!("Plain Blade {index}"), "Equip {1}")
                    .with_subtypes(vec!["Equipment"])
                    .id()
            })
            .collect();
        let mut runner = scenario.build();
        for sword in swords {
            engine::game::effects::attach::attach_to(runner.state_mut(), sword, legion);
        }
        to_attack(&mut runner, P0);
        attack(
            &mut runner,
            attackers
                .iter()
                .map(|id| (*id, AttackTarget::Player(P1)))
                .collect(),
        );
        to_blocks(&mut runner, P1);
        for blocked in 1..=3 {
            let assignments = attackers[..blocked]
                .iter()
                .map(|id| (legion, *id))
                .collect();
            let legal = copied(&runner)
                .act(GameAction::DeclareBlockers { assignments })
                .is_ok();
            assert_eq!(legal, blocked <= 1 + equipped, "{equipped} {blocked}");
        }
    }
}

/// CR 509.3b + CR 509.3d: nos dois sentidos, morre a criatura mais fraca do par; poderes iguais
/// não disparam.
#[test]
fn no_quarter_destroys_the_weaker_of_each_pair() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_enchantment_from_oracle(P2, "No Quarter", "Whenever a creature becomes blocked by a creature with lesser power, destroy the blocking creature.\nWhenever a creature blocks a creature with lesser power, destroy the attacking creature.");
    let pairs = [(3, 2), (2, 3), (2, 2)].map(|(attacks, blocks)| {
        (
            scenario.add_vanilla(P0, attacks, 9),
            scenario.add_vanilla(P1, blocks, 9),
        )
    });
    let mut runner = scenario.build();
    to_attack(&mut runner, P0);
    attack(
        &mut runner,
        pairs
            .iter()
            .map(|(id, _)| (*id, AttackTarget::Player(P1)))
            .collect(),
    );
    to_blocks(&mut runner, P1);
    runner
        .act(GameAction::DeclareBlockers {
            assignments: pairs
                .iter()
                .map(|(attacker, blocker)| (*blocker, *attacker))
                .collect(),
        })
        .expect("blocks");
    play_until(
        &mut runner,
        at(P0, Phase::PostCombatMain),
        |runner| match &runner.state().waiting_for {
            WaitingFor::OrderTriggers { triggers, .. } => Some(GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            }),
            _ => None,
        },
    );
    let gone = |id| zone(&runner, id) == Zone::Graveyard;
    assert_eq!(
        pairs.map(|(a, b)| (gone(a), gone(b))),
        [(false, true), (true, false), (false, false)]
    );
}

/// "A criatura bloqueadora" é a que bloqueou, também quando a fonte não está no combate.
#[test]
fn righteous_indignation_grows_the_blocker() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_enchantment_from_oracle(P2, "Righteous Indignation", "Whenever a creature blocks a black or red creature, the blocking creature gets +1/+1 until end of turn.");
    let red = scenario
        .add_creature(P0, "Red Attacker", 2, 2)
        .with_color(vec![ManaColor::Red])
        .id();
    let green = scenario
        .add_creature(P0, "Green Attacker", 2, 2)
        .with_color(vec![ManaColor::Green])
        .id();
    let [blocker, other] = [0; 2].map(|_| scenario.add_vanilla(P1, 1, 2));
    let mut runner = scenario.build();
    to_attack(&mut runner, P0);
    attack(
        &mut runner,
        vec![
            (red, AttackTarget::Player(P1)),
            (green, AttackTarget::Player(P1)),
        ],
    );
    to_blocks(&mut runner, P1);
    runner
        .act(GameAction::DeclareBlockers {
            assignments: vec![(blocker, red), (other, green)],
        })
        .expect("blocks");
    play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
    assert_eq!(zone(&runner, red), Zone::Graveyard);
    assert_eq!(zone(&runner, blocker), Zone::Battlefield);
    assert_eq!(zone(&runner, green), Zone::Battlefield);
    assert_eq!(zone(&runner, other), Zone::Graveyard);
}

/// CR 508.1d + CR 502.3: as criaturas do alvo atacam, e as dele não desviram no próximo desvirar
/// dele — inclusive a que chegou depois. As do terceiro jogador seguem livres.
#[test]
fn imaginary_threats_forces_the_attack_and_holds_the_untap() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let threats = scenario.add_spell_to_hand_from_oracle(P2, "Imaginary Threats", true, "Creatures target opponent controls attack this turn if able. During that player's next untap step, creatures they control don't untap.").id();
    let bear = scenario.add_vanilla(P0, 2, 2);
    let late = scenario.add_vanilla(P0, 2, 2);
    let land = scenario.add_basic_land(P0, ManaColor::Green);
    let other = scenario.add_vanilla(P1, 2, 2);
    let mut runner = scenario.build();
    play_until(
        &mut runner,
        |runner| quiet(runner) && runner.state().priority_player == P2,
        |_| None,
    );
    cast(&mut runner, threats);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(target_player(P0)),
        _ => None,
    });
    play_until(
        &mut runner,
        |runner| {
            matches!(
                runner.state().waiting_for,
                WaitingFor::DeclareAttackers { .. }
            )
        },
        |_| None,
    );
    assert!(copied(&runner)
        .act(GameAction::DeclareAttackers {
            attacks: vec![],
            bands: vec![]
        })
        .is_err());
    attack(
        &mut runner,
        vec![
            (bear, AttackTarget::Player(P1)),
            (late, AttackTarget::Player(P1)),
        ],
    );
    play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
    for id in [land, other] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    assert!(tapped(&runner, bear) && tapped(&runner, late));
    assert!(!tapped(&runner, land) && !tapped(&runner, other));
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    assert!(!tapped(&runner, bear) && !tapped(&runner, late));
}

// ---------------------------------------------------------------------------
// Instruções com uma condição que ficava de fora
// ---------------------------------------------------------------------------

/// CR 608.2h: o dano vai para quem usava o Equipamento; sem ninguém equipado, não há dano.
#[test]
fn unforge_strikes_the_creature_that_wore_the_equipment() {
    for worn in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let unforge = scenario.add_spell_to_hand_from_oracle(P0, "Unforge", true, "Destroy target Equipment. If that Equipment was attached to a creature, Unforge deals 2 damage to that creature.").id();
        let sword = scenario
            .add_artifact_from_oracle(P1, "Plain Blade", "Equip {1}")
            .with_subtypes(vec!["Equipment"])
            .id();
        let host = scenario.add_vanilla(P1, 2, 2);
        let other = scenario.add_vanilla(P2, 2, 2);
        let mut runner = scenario.build();
        if worn {
            engine::game::effects::attach::attach_to(runner.state_mut(), sword, host);
        }
        cast(&mut runner, unforge);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(sword)),
            _ => None,
        });
        assert_eq!(zone(&runner, sword), Zone::Graveyard);
        assert_eq!(zone(&runner, host) == Zone::Graveyard, worn);
        assert_eq!(zone(&runner, other), Zone::Battlefield);
    }
}

/// O nome conta num cemitério ou em permanente que não seja ficha; fora disso a mágica resolve.
#[test]
fn bazaar_of_wonders_counters_only_a_repeated_name() {
    for (place, countered) in [(0, false), (1, true), (2, true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_enchantment_from_oracle(P2, "Bazaar of Wonders", "When this enchantment enters, exile all graveyards.\nWhenever a player casts a spell, counter it if a card with the same name is in a graveyard or a nontoken permanent with the same name is on the battlefield.");
        match place {
            1 => {
                scenario.add_creature_to_graveyard(P1, "Echoed Bear", 2, 2);
            }
            2 => {
                scenario.add_creature(P2, "Echoed Bear", 2, 2);
            }
            _ => {}
        }
        scenario.add_creature(P1, "Other Bear", 2, 2);
        let bear = scenario.add_creature_to_hand(P0, "Echoed Bear", 2, 2).id();
        let mut runner = scenario.build();
        cast(&mut runner, bear);
        settle(&mut runner, |_| None);
        let end = if countered {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, bear), end, "{place}");
    }
}

/// CR 118.12: qualquer jogador pode pagar {2}; só então você descarta três cards.
#[test]
fn rhystic_scrying_discards_only_if_someone_pays() {
    for payer in [None, Some(P2)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let scrying = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Rhystic Scrying",
                false,
                "Draw three cards. Then if any player pays {2}, discard three cards.",
            )
            .id();
        let mut runner = scenario.build();
        give(&mut runner, P2, colorless(2));
        give(&mut runner, P1, colorless(2));
        cast(&mut runner, scrying);
        let mut asked = vec![];
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { player, .. }
            | WaitingFor::OpponentMayChoice { player, .. } => {
                asked.push(*player);
                Some(GameAction::DecideOptionalEffect {
                    accept: Some(*player) == payer,
                })
            }
            WaitingFor::DiscardChoice { cards, count, .. } => Some(GameAction::SelectCards {
                cards: cards.iter().take(*count).copied().collect(),
            }),
            _ => None,
        });
        assert!(asked.contains(&P1) && asked.contains(&P2), "{asked:?}");
        let hand = runner.state().players[0].hand.len();
        assert_eq!(hand, if payer.is_some() { 0 } else { 3 });
    }
}

/// CR 305.1 + CR 101.4: terrenos não entram; na manutenção, quem aceitar sacrifica dois terrenos
/// ou toma 5 de dano, e só então o encantamento é destruído.
#[test]
fn worms_of_the_earth_ends_by_lands_or_by_blood() {
    for (who, branch) in [(None, 0), (Some(P1), 0), (Some(P2), 1)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let worms = scenario.add_enchantment_from_oracle(P0, "Worms of the Earth", "Players can't play lands.\nLands can't enter the battlefield.\nAt the beginning of each upkeep, any player may sacrifice two lands of their choice or have this enchantment deal 5 damage to that player. If a player does either, destroy this enchantment.").id();
        let card = scenario.add_land_to_hand(P0, "Plain Field").id();
        let lands: Vec<ObjectId> = (0..3)
            .map(|_| scenario.add_basic_land(P1, ManaColor::Green))
            .collect();
        let mut runner = scenario.build();
        assert!(offered(
            &runner,
            |a| matches!(a, GameAction::PlayLand { object_id, .. } if *object_id == card)
        )
        .is_none());
        let mut choices = vec![];
        play_until(&mut runner, at(P1, Phase::Draw), |runner| {
            match &runner.state().waiting_for {
                WaitingFor::OptionalEffectChoice { player, .. }
                | WaitingFor::OpponentMayChoice { player, .. } => {
                    Some(GameAction::DecideOptionalEffect {
                        accept: Some(*player) == who,
                    })
                }
                WaitingFor::ChooseOneOfBranch { player, .. } => {
                    choices.push(*player);
                    Some(GameAction::ChooseBranch { index: branch })
                }
                WaitingFor::EffectZoneChoice { player, .. } => {
                    assert_eq!(*player, P1);
                    Some(GameAction::SelectCards {
                        cards: lands[..2].to_vec(),
                    })
                }
                _ => None,
            }
        });
        assert_eq!(choices, who.into_iter().collect::<Vec<_>>());
        assert_eq!(zone(&runner, worms) == Zone::Graveyard, who.is_some());
        let kept = lands
            .iter()
            .filter(|id| zone(&runner, **id) == Zone::Battlefield)
            .count();
        assert_eq!(kept, if who == Some(P1) { 1 } else { 3 });
        assert_eq!(runner.life(P2), if who == Some(P2) { 15 } else { 20 });
        assert_eq!((runner.life(P0), runner.life(P1)), (20, 20));
    }
}

/// O poder e a resistência vêm do card exilado; um card que não é criatura não dá nada.
#[test]
fn bioplasm_grows_by_the_exiled_creature() {
    for creature in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let ooze = scenario.add_creature_from_oracle(P0, "Bioplasm", 4, 4, "Whenever this creature attacks, exile the top card of your library. If it's a creature card, this creature gets +X/+Y until end of turn, where X is the exiled creature card's power and Y is its toughness.").id();
        let top = if creature {
            scenario
                .add_creature_to_library_top(P0, "Long Beast", 3, 1)
                .id()
        } else {
            scenario.add_card_to_library_top(P0, "Quiet Top")
        };
        let mut runner = scenario.build();
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(ooze, AttackTarget::Player(P1))]);
        settle(&mut runner, |_| None);
        assert_eq!(zone(&runner, top), Zone::Exile);
        let grown = &runner.state().objects[&ooze];
        let size = (grown.power, grown.toughness);
        let (power, toughness) = if creature { (7, 5) } else { (4, 4) };
        assert_eq!(size, (Some(power), Some(toughness)));
    }
}

/// Um verso simples: sem ele, "converter" não teria o que mostrar.
fn bare_back_face() -> BackFaceData {
    BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: "Quiet Back".to_string(),
        power: Some(5),
        toughness: Some(1),
        loyalty: None,
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![],
            core_types: vec![CoreType::Creature],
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

/// CR 608.2c: só com 8 ou mais de poder somado entre os atacantes ele se converte.
#[test]
fn ultra_magnus_converts_only_with_eight_power_attacking() {
    for (ally, converts) in [(3, false), (4, true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let magnus = scenario.add_creature_from_oracle(P0, "Ultra Magnus, Armored Carrier", 4, 7, "Haste\nFormidable — Whenever Ultra Magnus attacks, attacking creatures you control gain indestructible until end of turn. If those creatures have total power 8 or greater, convert Ultra Magnus.").id();
        let friend = scenario.add_vanilla(P0, ally, 4);
        let home = scenario.add_vanilla(P0, 6, 6);
        let mut runner = scenario.build();
        runner
            .state_mut()
            .objects
            .get_mut(&magnus)
            .unwrap()
            .back_face = Some(bare_back_face());
        to_attack(&mut runner, P0);
        attack(
            &mut runner,
            vec![
                (magnus, AttackTarget::Player(P1)),
                (friend, AttackTarget::Player(P2)),
            ],
        );
        settle(&mut runner, |_| None);
        assert_eq!(runner.state().objects[&magnus].transformed, converts);
        let tough = |id: ObjectId| {
            runner.state().objects[&id]
                .has_keyword(&engine::types::keywords::Keyword::Indestructible)
        };
        assert!(tough(magnus) && tough(friend) && !tough(home));
    }
}

// ---------------------------------------------------------------------------
// Nome escolhido, duas cores, sacrifício
// ---------------------------------------------------------------------------

/// CR 601.2a + CR 602.2: só a mágica ou a fonte com o nome escolhido dispara.
#[test]
fn kai_winn_and_silverquill_silencer_hear_only_the_chosen_name() {
    for (name, text, activation) in [
        ("Kai Winn, Faithless Leader", "As Kai Winn enters, choose a nonland card name.\nWhenever an opponent casts a spell with the chosen name or activates an ability of a source with the chosen name, that player loses 3 life.", true),
        ("Silverquill Silencer", "As this creature enters, choose a nonland card name.\nWhenever an opponent casts a spell with the chosen name, they lose 3 life and you draw a card.", false),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let listener = scenario
            .add_creature_to_hand_from_oracle(P0, name, 3, 1, text)
            .id();
        let named = scenario.add_spell_to_hand_from_oracle(P1, "Spoken Word", true, "You gain 1 life.").id();
        let other = scenario.add_spell_to_hand_from_oracle(P1, "Other Word", true, "You gain 1 life.").id();
        let gadget = scenario.add_artifact_from_oracle(P2, "Spoken Word", "{0}: You gain 1 life.").id();
        let trinket = scenario.add_artifact_from_oracle(P2, "Trinket", "{0}: You gain 1 life.").id();
        let mut runner = scenario.build();
        runner.state_mut().all_card_names =
            std::sync::Arc::from(["Spoken Word".to_string(), "Other Word".to_string()]);
        runner.state_mut().card_face_registry = std::sync::Arc::new(
            [(
                "spoken word".to_string(),
                engine::types::card::CardFace {
                    name: "Spoken Word".to_string(),
                    card_type: CardType {
                        core_types: vec![CoreType::Instant],
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )]
            .into_iter()
            .collect(),
        );
        cast(&mut runner, listener);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: "Spoken Word".to_string(),
            }),
            _ => None,
        });
        let wait_for = |runner: &mut GameRunner, player| {
            play_until(
                runner,
                |runner| quiet(runner) && runner.state().priority_player == player,
                |_| None,
            )
        };
        wait_for(&mut runner, P1);
        cast(&mut runner, other);
        settle(&mut runner, |_| None);
        assert_eq!(runner.life(P1), 21, "{name}");
        wait_for(&mut runner, P1);
        cast(&mut runner, named);
        settle(&mut runner, |_| None);
        assert_eq!(runner.life(P1), 19, "{name}");
        wait_for(&mut runner, P2);
        assert!(activate(&mut runner, trinket, 0));
        settle(&mut runner, |_| None);
        assert_eq!(runner.life(P2), 21, "{name}");
        wait_for(&mut runner, P2);
        assert!(activate(&mut runner, gadget, 0));
        settle(&mut runner, |_| None);
        assert_eq!(runner.life(P2), if activation { 19 } else { 22 }, "{name}");
    }
}

/// CR 105.2: "tanto uma cor quanto a outra" exige as duas, e aceita outras além delas. Cada Mimic
/// tem o seu par, e muda de tamanho só com ele.
#[test]
fn every_two_color_mimic_needs_both_of_its_colors() {
    use engine::types::keywords::Keyword;
    use ManaColor::{Black, Blue, Green, Red, White};
    let mimics = [
        (
            "Battlegate Mimic",
            "red and white",
            "4/2",
            "gains first strike until end of turn",
            [Red, White],
            Blue,
            (4, 2),
            Some(Keyword::FirstStrike),
        ),
        (
            "Nightsky Mimic",
            "white and black",
            "4/4",
            "gains flying until end of turn",
            [White, Black],
            Blue,
            (4, 4),
            Some(Keyword::Flying),
        ),
        (
            "Riverfall Mimic",
            "blue and red",
            "3/3",
            "can't be blocked this turn",
            [Blue, Red],
            White,
            (3, 3),
            None,
        ),
        (
            "Shorecrasher Mimic",
            "green and blue",
            "5/3",
            "gains trample until end of turn",
            [Green, Blue],
            White,
            (5, 3),
            Some(Keyword::Trample),
        ),
        (
            "Woodlurker Mimic",
            "black and green",
            "4/5",
            "gains wither until end of turn",
            [Black, Green],
            White,
            (4, 5),
            Some(Keyword::Wither),
        ),
    ];
    for (name, pair, size, gain, [one, other], third, grown, keyword) in mimics {
        for (colors, grows) in [
            (vec![one], false),
            (vec![other], false),
            (vec![one, other], true),
            (vec![one, other, third], true),
        ] {
            let mut scenario = GameScenario::new_n_player(3, 7);
            scenario.at_phase(Phase::PreCombatMain);
            libraries(&mut scenario, &[P0, P1, P2]);
            let text = format!("Whenever you cast a spell that's both {pair}, this creature has base power and toughness {size} until end of turn and {gain}.");
            let mimic = scenario
                .add_creature_from_oracle(P0, name, 2, 1, &text)
                .id();
            let guard = scenario.add_vanilla(P1, 2, 2);
            let spell = scenario
                .add_creature_to_hand(P0, "Painted Bear", 2, 2)
                .with_color(colors)
                .id();
            let mut runner = scenario.build();
            cast(&mut runner, spell);
            settle(&mut runner, |_| None);
            let object = &runner.state().objects[&mimic];
            let now = (object.power.unwrap(), object.toughness.unwrap());
            assert_eq!(now, if grows { grown } else { (2, 1) }, "{name}");
            if let Some(keyword) = &keyword {
                assert_eq!(object.has_keyword(keyword), grows, "{name}");
                continue;
            }
            to_attack(&mut runner, P0);
            attack(&mut runner, vec![(mimic, AttackTarget::Player(P1))]);
            assert_eq!(
                may_block(&mut runner, vec![(guard, mimic)]),
                !grows,
                "{name}"
            );
        }
    }
}

/// CR 603.4 + CR 701.21a: um artefato destruído oferece a compra; um sacrificado, não.
#[test]
fn urzas_miter_ignores_sacrificed_artifacts() {
    for sacrificed in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_artifact_from_oracle(P0, "Urza's Miter", "Whenever an artifact you control is put into a graveyard from the battlefield, if it wasn't sacrificed, you may pay {3}. If you do, draw a card.");
        let trinket = scenario
            .add_artifact_from_oracle(
                P0,
                "Trinket",
                "{0}, Sacrifice this artifact: You gain 1 life.",
            )
            .id();
        let smash = scenario
            .add_spell_to_hand_from_oracle(P0, "Smash", true, "Destroy target artifact.")
            .id();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(3));
        if sacrificed {
            assert!(activate(&mut runner, trinket, 0));
        } else {
            cast(&mut runner, smash);
        }
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(trinket)),
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, trinket), Zone::Graveyard);
        let hand = runner.state().players[0].hand.len();
        assert_eq!(hand, usize::from(sacrificed) + usize::from(!sacrificed));
        assert_eq!(
            runner.state().players[0].mana_pool.total(),
            if sacrificed { 3 } else { 0 }
        );
    }
}

// ---------------------------------------------------------------------------
// Bloqueios trocados depois de declarados
// ---------------------------------------------------------------------------

/// Ataca P1 com `attackers`, bloqueia e para na etapa de bloqueadores com a prioridade de P0.
fn blocked_combat(
    runner: &mut GameRunner,
    attackers: &[ObjectId],
    blocks: Vec<(ObjectId, ObjectId)>,
) {
    to_attack(runner, P0);
    attack(
        runner,
        attackers
            .iter()
            .map(|id| (*id, AttackTarget::Player(P1)))
            .collect(),
    );
    to_blocks(runner, P1);
    runner
        .act(GameAction::DeclareBlockers {
            assignments: blocks,
        })
        .expect("blocks");
}

fn is_blocked(runner: &GameRunner, attacker: ObjectId) -> bool {
    runner
        .state()
        .combat
        .as_ref()
        .expect("combat")
        .attackers
        .iter()
        .find(|info| info.object_id == attacker)
        .expect("attacking")
        .blocked
}

/// CR 509.1h: quem só ela bloqueava deixa de estar bloqueado; quem tinha outro bloqueador segue
/// bloqueado. Ela pode bloquear outro atacante, ou nenhum.
#[test]
fn false_orders_releases_and_may_move_the_blocker() {
    for (second_blocker, moves) in [(false, false), (false, true), (true, true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let orders = scenario.add_spell_to_hand_from_oracle(P0, "False Orders", true, "Cast this spell only during the declare blockers step.\nRemove target creature defending player controls from combat. Creatures it was blocking that had become blocked by only that creature this combat become unblocked. You may have it block an attacking creature of your choice.").id();
        let big = scenario.add_vanilla(P0, 5, 5);
        let small = scenario.add_vanilla(P0, 1, 1);
        let flyer = scenario.add_creature(P0, "High Bird", 1, 1).flying().id();
        let guard = scenario.add_vanilla(P1, 2, 2);
        let other = scenario.add_vanilla(P1, 0, 9);
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&orders].card_id;
        let early = GameAction::CastSpell {
            object_id: orders,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        };
        assert!(copied(&runner).act(early).is_err());
        let mut blocks = vec![(guard, big)];
        if second_blocker {
            blocks.push((other, big));
        }
        blocked_combat(&mut runner, &[big, small, flyer], blocks);
        cast(&mut runner, orders);
        let mut offered_attackers = None;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(guard)),
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: moves })
            }
            WaitingFor::ChooseObjectsSelection { eligible, .. } => {
                offered_attackers = Some(eligible.clone());
                Some(GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(small)],
                })
            }
            _ => None,
        });
        assert_eq!(is_blocked(&runner, big), second_blocker);
        assert_eq!(is_blocked(&runner, small), moves);
        if moves {
            let eligible = offered_attackers.expect("chosen among attackers");
            assert!(
                !eligible.contains(&TargetRef::Object(flyer)),
                "{eligible:?}"
            );
        }
        play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
        let life = 20 - 1 - if second_blocker { 0 } else { 5 } - if moves { 0 } else { 1 };
        assert_eq!(runner.life(P1), life);
        let small_end = if moves {
            Zone::Graveyard
        } else {
            Zone::Battlefield
        };
        assert_eq!(zone(&runner, small), small_end);
    }
}

/// CR 509.3b: o bloqueio trocado conta como bloqueio, e dispara "sempre que bloquear".
#[test]
fn balduvian_warlord_makes_the_blocker_block_another() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let warlord = scenario.add_creature_from_oracle(P0, "Balduvian Warlord", 3, 2, "{T}: Remove target blocking creature from combat. Creatures it was blocking that hadn't become blocked by another creature this combat become unblocked, then it blocks an attacking creature of your choice. Activate only during the declare blockers step.").id();
    let big = scenario.add_vanilla(P0, 5, 5);
    let small = scenario.add_vanilla(P0, 1, 1);
    let guard = scenario
        .add_creature_from_oracle(
            P1,
            "Glad Guard",
            2,
            2,
            "Whenever this creature blocks, you gain 1 life.",
        )
        .id();
    let mut runner = scenario.build();
    assert!(!activate(&mut copied(&runner), warlord, 0));
    blocked_combat(&mut runner, &[big, small], vec![(guard, big)]);
    settle(&mut runner, |_| None);
    assert_eq!(runner.life(P1), 21);
    assert!(activate(&mut runner, warlord, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(target(guard)),
        WaitingFor::ChooseObjectsSelection { .. } => Some(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(small)],
        }),
        _ => None,
    });
    assert!(!is_blocked(&runner, big) && is_blocked(&runner, small));
    assert_eq!(runner.life(P1), 22);
    play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
    assert_eq!(runner.life(P1), 17);
    assert_eq!(zone(&runner, small), Zone::Graveyard);
}

/// CR 705.2: perdendo a moeda ela sai do combate, não bloqueia mais, e o atacante passa; ganhando,
/// o bloqueio segue.
#[test]
fn ydwen_efreet_lets_the_attacker_through_on_a_lost_flip() {
    let mut seen = [false, false];
    for seed in 0..12 {
        let mut scenario = GameScenario::new_n_player(3, seed);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let attacker = scenario.add_vanilla(P0, 2, 2);
        let efreet = scenario.add_creature_from_oracle(P1, "Ydwen Efreet", 3, 6, "Whenever this creature blocks, flip a coin. If you lose the flip, remove this creature from combat and it can't block this turn. Creatures it was blocking that had become blocked by only this creature this combat become unblocked.").id();
        let mut runner = scenario.build();
        blocked_combat(&mut runner, &[attacker], vec![(efreet, attacker)]);
        settle(&mut runner, |_| None);
        let lost = !runner
            .state()
            .combat
            .as_ref()
            .unwrap()
            .blocker_to_attacker
            .contains_key(&efreet);
        seen[usize::from(lost)] = true;
        assert_eq!(is_blocked(&runner, attacker), !lost);
        play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
        assert_eq!(runner.life(P1), if lost { 18 } else { 20 });
        let end = if lost {
            Zone::Battlefield
        } else {
            Zone::Graveyard
        };
        assert_eq!(zone(&runner, attacker), end);
    }
    assert_eq!(seen, [true, true]);
}

/// Os bloqueadores trocam de atacante só se todos puderem bloquear o outro.
#[test]
fn general_jarkeld_trades_the_blockers_of_two_attackers() {
    for evasive in [false, true] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let general = scenario.add_creature_from_oracle(P0, "General Jarkeld", 1, 2, "{T}: Choose two target blocked attacking creatures. If each of those creatures could be blocked by all creatures that the other is blocked by, each creature that's blocking exactly one of those attacking creatures stops blocking it and is blocking the other attacking creature. Activate only during the declare blockers step.").id();
        let bear = scenario.add_vanilla(P0, 2, 2);
        let other = if evasive {
            scenario.add_creature(P0, "High Bird", 2, 2).flying().id()
        } else {
            scenario.add_vanilla(P0, 2, 2)
        };
        let ground = scenario.add_vanilla(P1, 1, 1);
        let archer = scenario.add_creature(P1, "Archer", 1, 9).reach().id();
        let mut runner = scenario.build();
        blocked_combat(
            &mut runner,
            &[bear, other],
            vec![(ground, bear), (archer, other)],
        );
        assert!(activate(&mut runner, general, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => {
                let first = offered(runner, |a| *a == target(bear));
                Some(first.unwrap_or_else(|| target(other)))
            }
            _ => None,
        });
        let blocking =
            |id: ObjectId| runner.state().combat.as_ref().unwrap().blocker_to_attacker[&id].clone();
        let traded = !evasive;
        assert_eq!(blocking(ground), [if traded { other } else { bear }]);
        assert_eq!(blocking(archer), [if traded { bear } else { other }]);
    }
}

// ---------------------------------------------------------------------------
// Tudo ao mesmo tempo, e auras que mudam de terreno
// ---------------------------------------------------------------------------

/// CR 702.26a: quem volta não sai de novo, quem tem phasing sai; o resto fica.
#[test]
fn time_and_tide_phases_both_ways_at_once() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let tide = scenario.add_spell_to_hand_from_oracle(P0, "Time and Tide", true, "Simultaneously, all phased-out creatures phase in and all creatures with phasing phase out.").id();
    let phasing = engine::types::keywords::Keyword::Phasing;
    let present = scenario
        .add_creature(P1, "Fading Bear", 2, 2)
        .with_keyword(phasing.clone())
        .id();
    let absent = scenario
        .add_creature(P2, "Gone Bear", 2, 2)
        .with_keyword(phasing)
        .id();
    let plain = scenario.add_vanilla(P0, 2, 2);
    let mut runner = scenario.build();
    engine::game::phasing::phase_out_object(
        runner.state_mut(),
        absent,
        engine::game::game_object::PhaseOutCause::Directly,
        &mut vec![],
    );
    cast(&mut runner, tide);
    settle(&mut runner, |_| None);
    let here = |id: ObjectId| runner.state().objects[&id].is_phased_in();
    assert!(!here(present) && here(absent) && here(plain));
}

/// CR 303.4j: o terreno morre e o jogador dele leva a Aura para um terreno à escolha dele; com a
/// Kudzu isso é opcional, e recusando ela vai para o cemitério.
#[test]
fn steam_vines_and_kudzu_move_to_a_land_that_player_chooses() {
    let vines = "Enchant land\nWhen enchanted land becomes tapped, destroy it and this Aura deals 1 damage to that land's controller. That player attaches this Aura to a land of their choice.";
    let kudzu = "Enchant land\nWhen enchanted land becomes tapped, destroy it. That land's controller may attach this Aura to a land of their choice.";
    for (name, text, damage, accept) in [
        ("Steam Vines", vines, 1, true),
        ("Kudzu", kudzu, 0, true),
        ("Kudzu", kudzu, 0, false),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let aura = scenario
            .add_enchantment_from_oracle(P0, name, text)
            .with_subtypes(vec!["Aura"])
            .id();
        let first = scenario.add_basic_land(P1, ManaColor::Green);
        let next = scenario.add_basic_land(P2, ManaColor::Red);
        let mut runner = scenario.build();
        engine::game::effects::attach::attach_to(runner.state_mut(), aura, first);
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == P1,
            |_| None,
        );
        let (_, _, by_object) = engine::ai_support::legal_actions_full(runner.state());
        let tap = by_object[&first]
            .iter()
            .find(|a| matches!(a, GameAction::TapLandForMana { .. }))
            .cloned()
            .expect("taps");
        runner.act(tap).expect("taps for mana");
        let mut chooser = None;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(*player, P1, "{name}");
                Some(GameAction::DecideOptionalEffect { accept })
            }
            WaitingFor::ChooseObjectsSelection { player, .. } => {
                chooser = Some(*player);
                Some(GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(next)],
                })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, first), Zone::Graveyard, "{name}");
        assert_eq!(runner.life(P1), 20 - damage, "{name}");
        assert_eq!(chooser, accept.then_some(P1), "{name}");
        assert_eq!(
            zone(&runner, aura),
            if accept {
                Zone::Battlefield
            } else {
                Zone::Graveyard
            }
        );
        if accept {
            let host = runner.state().objects[&aura].attached_to;
            assert_eq!(
                host,
                Some(engine::game::game_object::AttachTarget::Object(next))
            );
        }
    }
}

/// CR 608.2h: poder = resistência da outra menos 1; resistência = 1 mais o poder dela, fixados na
/// resolução.
#[test]
fn sworn_defender_sizes_itself_against_its_opponent() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let beast = scenario.add_vanilla(P0, 5, 4);
    let bystander = scenario.add_vanilla(P0, 9, 9);
    let knight = scenario.add_creature_from_oracle(P1, "Sworn Defender", 1, 3, "{1}: This creature's power becomes the toughness of target creature blocking or being blocked by this creature minus 1 until end of turn, and its toughness becomes 1 plus the power of that creature until end of turn.").id();
    let mut runner = scenario.build();
    blocked_combat(&mut runner, &[beast], vec![(knight, beast)]);
    give(&mut runner, P1, colorless(1));
    play_until(
        &mut runner,
        |runner| quiet(runner) && runner.state().priority_player == P1,
        |_| None,
    );
    give(&mut runner, P1, colorless(1));
    assert!(activate(&mut runner, knight, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => {
            assert!(
                offered(runner, |a| *a == target(bystander)).is_none(),
                "{:?}",
                runner.state().waiting_for
            );
            Some(target(beast))
        }
        _ => None,
    });
    let size = |runner: &GameRunner| {
        let knight = &runner.state().objects[&knight];
        (knight.power, knight.toughness)
    };
    assert_eq!(size(&runner), (Some(3), Some(6)));
    play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
    assert_eq!(zone(&runner, knight), Zone::Battlefield);
    assert_eq!(size(&runner), (Some(3), Some(6)));
}

/// CR 603.7a + CR 110.2a: volta na próxima manutenção do oponente alvo, sob o controle dele; e no
/// fim do turno dele sacrifica as outras criaturas dele, todas.
#[test]
fn plague_reaver_comes_back_for_the_target_opponent() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.with_cards_in_hand(P0, &["Spare One", "Spare Two"]);
    let reaver = scenario.add_creature_from_oracle(P0, "Plague Reaver", 6, 5, "At the beginning of your end step, sacrifice each other creature you control.\nDiscard two cards, Sacrifice this creature: Choose target opponent. Return this creature to the battlefield under that player's control at the beginning of their next upkeep.").id();
    let mine = scenario.add_vanilla(P0, 1, 1);
    let theirs = [
        scenario.add_vanilla(P2, 1, 1),
        scenario.add_vanilla(P2, 1, 1),
    ];
    let mut runner = scenario.build();
    assert!(activate(&mut runner, reaver, 0));
    let answer = |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(target_player(P2)),
        WaitingFor::PayCost { choices, .. } => Some(GameAction::SelectCards {
            cards: choices.iter().take(2).copied().collect(),
        }),
        _ => None,
    };
    settle(&mut runner, answer);
    assert_eq!(zone(&runner, reaver), Zone::Graveyard);
    play_until(&mut runner, at(P1, Phase::PreCombatMain), answer);
    assert_eq!(zone(&runner, reaver), Zone::Graveyard);
    play_until(&mut runner, at(P2, Phase::Draw), answer);
    assert_eq!(zone(&runner, reaver), Zone::Battlefield);
    assert_eq!(runner.state().objects[&reaver].controller, P2);
    play_until(&mut runner, at(P0, Phase::Upkeep), answer);
    assert_eq!(theirs.map(|id| zone(&runner, id)), [Zone::Graveyard; 2]);
    assert_eq!(zone(&runner, mine), Zone::Battlefield);
    assert_eq!(zone(&runner, reaver), Zone::Battlefield);
}

/// CR 118.12a + CR 603.12: descartando, ela fica e destrói uma permanente de valor de mana até o do
/// card descartado; sem descartar, é sacrificada.
#[test]
fn argentum_masticore_destroys_by_the_discarded_card() {
    for discards in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let masticore = scenario.add_creature_from_oracle(P1, "Argentum Masticore", 5, 5, "First strike, protection from multicolored\nAt the beginning of your upkeep, sacrifice this creature unless you discard a card. When you discard a card this way, destroy target nonland permanent an opponent controls with mana value less than or equal to the mana value of the discarded card.").id();
        let fodder = scenario
            .add_spell_to_hand(P1, "Costly Word", true)
            .with_mana_cost(ManaCost::generic(3))
            .id();
        let cheap = scenario
            .add_creature(P0, "Cheap Bear", 2, 2)
            .with_mana_cost(ManaCost::generic(3))
            .id();
        let dear = scenario
            .add_creature(P2, "Dear Bear", 2, 2)
            .with_mana_cost(ManaCost::generic(4))
            .id();
        let mut runner = scenario.build();
        play_until(&mut runner, at(P1, Phase::Draw), |runner| {
            match &runner.state().waiting_for {
                WaitingFor::OptionalEffectChoice { .. } => {
                    Some(GameAction::DecideOptionalEffect { accept: discards })
                }
                WaitingFor::DiscardChoice { .. } => Some(GameAction::SelectCards {
                    cards: vec![fodder],
                }),
                WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                    assert!(offered(runner, |a| *a == target(dear)).is_none());
                    Some(target(cheap))
                }
                _ => None,
            }
        });
        assert_eq!(zone(&runner, masticore) == Zone::Battlefield, discards);
        assert_eq!(zone(&runner, fodder) == Zone::Graveyard, discards);
        assert_eq!(zone(&runner, cheap) == Zone::Graveyard, discards);
        assert_eq!(zone(&runner, dear), Zone::Battlefield);
    }
}

// ---------------------------------------------------------------------------
// Mentoria, embalsamar e eternizar
// ---------------------------------------------------------------------------

/// CR 702.134c: a criatura que recebeu a mentoria ganha o marcador de escudo, e só quando quem
/// mentora é a equipada.
#[test]
fn aegis_of_the_legion_shields_the_mentored_creature() {
    for equipped in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let aegis = scenario
            .add_artifact_from_oracle(P0, "Aegis of the Legion", "Equipped creature gets +1/+1 and has mentor.\nWhenever equipped creature mentors a creature, put a shield counter on that creature.\nEquip {3}")
            .with_subtypes(vec!["Equipment"])
            .id();
        let teacher = scenario
            .add_creature_from_oracle(P0, "Plain Teacher", 3, 3, "Mentor")
            .id();
        let pupil = scenario.add_vanilla(P0, 1, 1);
        let mut runner = scenario.build();
        if equipped {
            engine::game::effects::attach::attach_to(runner.state_mut(), aegis, teacher);
        }
        to_attack(&mut runner, P0);
        attack(
            &mut runner,
            vec![
                (teacher, AttackTarget::Player(P1)),
                (pupil, AttackTarget::Player(P2)),
            ],
        );
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                Some(target(pupil))
            }
            WaitingFor::OrderTriggers { triggers, .. } => Some(GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            }),
            _ => None,
        });
        let counters = |kind: CounterType| {
            runner.state().objects[&pupil]
                .counters
                .get(&kind)
                .copied()
                .unwrap_or(0)
        };
        let taught = if equipped { 2 } else { 1 };
        assert_eq!(counters(CounterType::Plus1Plus1), taught);
        assert_eq!(counters(CounterType::Shield), if equipped { 2 } else { 0 });
    }
}

/// CR 702.128a + CR 702.129a: cada uma das duas habilidades compra um card; outra habilidade do
/// cemitério, não.
#[test]
fn vizier_of_the_anointed_draws_for_embalm_and_eternalize() {
    for (text, draws) in [
        ("Embalm {2}", true),
        ("Eternalize {2}", true),
        (
            "{2}, Exile this card from your graveyard: You gain 1 life.",
            false,
        ),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_creature_from_oracle(P0, "Vizier of the Anointed", 2, 4, "When this creature enters, you may search your library for a creature card with eternalize or embalm, put that card into your graveyard, then shuffle.\nWhenever you activate an eternalize or embalm ability, draw a card.");
        let mummy = scenario
            .add_creature_to_graveyard(P0, "Wrapped Bear", 2, 2)
            .from_oracle_text(text)
            .id();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(2));
        assert!(activate(&mut runner, mummy, 0), "{text}");
        settle(&mut runner, |_| None);
        assert_eq!(zone(&runner, mummy), Zone::Exile, "{text}");
        assert_eq!(
            runner.state().players[0].hand.len(),
            usize::from(draws),
            "{text}"
        );
    }
}

// ---------------------------------------------------------------------------
// Ficha e fonte que saem juntas; nome procurado
// ---------------------------------------------------------------------------

/// CR 603.7a: saindo o encantamento, a ficha é exilada; saindo a ficha, ele é sacrificado.
#[test]
fn dance_of_many_and_stangg_leave_with_their_tokens() {
    let dance = "When this enchantment enters, create a token that's a copy of target nontoken creature.\nWhen this enchantment leaves the battlefield, exile the token.\nWhen the token leaves the battlefield, sacrifice this enchantment.\nAt the beginning of your upkeep, sacrifice this enchantment unless you pay {U}{U}.";
    let stangg = "When Stangg enters, create Stangg Twin, a legendary 3/4 red and green Human Warrior creature token. Exile that token when Stangg leaves the battlefield. Sacrifice Stangg when that token leaves the battlefield.";
    for name in ["Dance of Many", "Stangg"] {
        for token_first in [true, false] {
            let mut scenario = GameScenario::new_n_player(3, 7);
            scenario.at_phase(Phase::PreCombatMain);
            libraries(&mut scenario, &[P0, P1, P2]);
            let maker = if name == "Stangg" {
                scenario
                    .add_creature_to_hand_from_oracle(P0, name, 3, 4, stangg)
                    .id()
            } else {
                scenario
                    .add_enchantment_to_hand_from_oracle(P0, name, dance)
                    .id()
            };
            let bear = scenario.add_creature(P1, "Echoed Bear", 2, 2).id();
            let bounce = scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    "Push Away",
                    true,
                    "Return target permanent to its owner's hand.",
                )
                .id();
            let mut runner = scenario.build();
            cast(&mut runner, maker);
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                    Some(target(bear))
                }
                _ => None,
            });
            let tokens = |runner: &GameRunner| -> Vec<ObjectId> {
                runner
                    .state()
                    .battlefield
                    .iter()
                    .copied()
                    .filter(|id| runner.state().objects[id].is_token)
                    .collect()
            };
            let made = tokens(&runner);
            assert_eq!(made.len(), 1, "{name}");
            assert_eq!(zone(&runner, maker), Zone::Battlefield, "{name}");
            let leaves = if token_first { made[0] } else { maker };
            cast(&mut runner, bounce);
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::TargetSelection { .. } => Some(target(leaves)),
                _ => None,
            });
            assert!(tokens(&runner).is_empty(), "{name} {token_first}");
            let end = if token_first {
                Zone::Graveyard
            } else {
                Zone::Hand
            };
            assert_eq!(zone(&runner, maker), end, "{name} {token_first}");
            assert_eq!(zone(&runner, bear), Zone::Battlefield);
        }
    }
}

/// Só o oponente que conjurou o mesmo nome neste turno perde 6 de vida.
#[test]
fn grim_reminder_punishes_the_opponent_who_cast_that_name() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let reminder = scenario.add_spell_to_hand_from_oracle(P0, "Grim Reminder", true, "Search your library for a nonland card and reveal it. Each opponent who cast a spell this turn with the same name as that card loses 6 life. Then shuffle.\n{B}{B}: Return this card from your graveyard to your hand. Activate only during your upkeep.").id();
    let said = scenario
        .add_spell_to_hand_from_oracle(P1, "Spoken Word", true, "You gain 1 life.")
        .id();
    let other = scenario
        .add_spell_to_hand_from_oracle(P2, "Other Word", true, "You gain 1 life.")
        .id();
    let wanted = scenario.add_card_to_library_top(P0, "Spoken Word");
    let mut runner = scenario.build();
    for (player, spell) in [(P1, said), (P2, other)] {
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == player,
            |_| None,
        );
        cast(&mut runner, spell);
        settle(&mut runner, |_| None);
    }
    play_until(
        &mut runner,
        |runner| quiet(runner) && runner.state().priority_player == P0,
        |_| None,
    );
    cast(&mut runner, reminder);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::SearchChoice { .. } => Some(GameAction::SelectCards {
            cards: vec![wanted],
        }),
        _ => None,
    });
    assert_eq!((runner.life(P1), runner.life(P2)), (15, 21));
    assert_eq!(runner.life(P0), 20);
    assert_eq!(zone(&runner, wanted), Zone::Library);
}

// ---------------------------------------------------------------------------
// Custos e números lembrados
// ---------------------------------------------------------------------------

/// CR 121.1: só o último card comprado no turno paga o custo; sem compra no turno, nada paga.
#[test]
fn jandors_ring_discards_only_the_last_drawn_card() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.with_cards_in_hand(P0, &["Old Card"]);
    let ring = scenario
        .add_artifact_from_oracle(
            P0,
            "Jandor's Ring",
            "{2}, {T}, Discard the last card you drew this turn: Draw a card.",
        )
        .id();
    let insight = scenario
        .add_spell_to_hand_from_oracle(P0, "Insight", true, "Draw two cards.")
        .id();
    let mut runner = scenario.build();
    give(&mut runner, P0, colorless(2));
    assert!(!activate(&mut copied(&runner), ring, 0));
    cast(&mut runner, insight);
    settle(&mut runner, |_| None);
    let last = *runner.state().players[0].hand.last().unwrap();
    assert!(activate(&mut runner, ring, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::PayCost { choices, .. } => {
            assert_eq!(choices.as_slice(), [last]);
            Some(GameAction::SelectCards { cards: vec![last] })
        }
        _ => None,
    });
    assert_eq!(zone(&runner, last), Zone::Graveyard);
    assert_eq!(runner.state().players[0].hand.len(), 3);
}

/// CR 608.2k: a criatura virada no custo não pode ser o alvo.
#[test]
fn veterans_voice_boosts_another_creature() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let veteran = scenario.add_vanilla(P0, 2, 2);
    let friend = scenario.add_vanilla(P0, 1, 1);
    let voice = scenario.add_enchantment_from_oracle(P0, "Veteran's Voice", "Enchant creature you control\nTap enchanted creature: Target creature other than the creature tapped this way gets +2/+1 until end of turn. Activate only if enchanted creature is untapped.").with_subtypes(vec!["Aura"]).id();
    let mut runner = scenario.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), voice, veteran);
    assert!(activate(&mut runner, voice, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => {
            assert!(offered(runner, |a| *a == target(veteran)).is_none());
            Some(target(friend))
        }
        _ => None,
    });
    assert!(tapped(&runner, veteran));
    let grown = &runner.state().objects[&friend];
    assert_eq!((grown.power, grown.toughness), (Some(3), Some(2)));
    assert!(!activate(&mut runner, voice, 0));
}

/// O oponente diz o número; você escolhe entre a vida e o resto das permanentes dele.
#[test]
fn choice_of_damnations_takes_life_or_all_but_that_many() {
    for (number, life) in [(3, true), (1, false), (5, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let choice = scenario.add_spell_to_hand_from_oracle(P0, "Choice of Damnations", false, "Target opponent chooses a number. You may have that player lose that much life. If you don't, that player sacrifices all but that many permanents of their choice.").id();
        let bears: Vec<ObjectId> = (0..3).map(|_| scenario.add_vanilla(P2, 1, 1)).collect();
        let other = scenario.add_vanilla(P1, 1, 1);
        let mut runner = scenario.build();
        cast(&mut runner, choice);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target_player(P2)),
            WaitingFor::NamedChoice { player, .. } => {
                assert_eq!(*player, P2);
                Some(GameAction::ChooseOption {
                    choice: number.to_string(),
                })
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(*player, P0);
                Some(GameAction::DecideOptionalEffect { accept: life })
            }
            WaitingFor::EffectZoneChoice { player, count, .. } => {
                assert_eq!(*player, P2);
                Some(GameAction::SelectCards {
                    cards: bears[..*count].to_vec(),
                })
            }
            _ => None,
        });
        let kept = bears
            .iter()
            .filter(|id| zone(&runner, **id) == Zone::Battlefield)
            .count();
        assert_eq!(kept, if life { 3 } else { 3.min(number as usize) });
        assert_eq!(runner.life(P2), if life { 20 - number } else { 20 });
        assert_eq!(zone(&runner, other), Zone::Battlefield);
    }
}

/// CR 508.1d: cada escolhido ataca o outro, e só ele.
#[test]
fn the_brothers_war_sets_two_players_on_each_other() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let saga = scenario.add_enchantment_to_hand_from_oracle(P0, "The Brothers' War", "").with_subtypes(vec!["Saga"]).from_oracle_text("I — Create two tapped Powerstone tokens.\nII — Choose two target players. Until your next turn, each creature they control attacks the other chosen player each combat if able.\nIII — This Saga deals X damage to any target and X damage to any other target, where X is the number of artifacts you control.").id();
    let old = scenario.add_vanilla(P1, 2, 2);
    let mut runner = scenario.build();
    cast(&mut runner, saga);
    let mut picks = vec![P1, P2];
    let mut answer = move |runner: &GameRunner| match &runner.state().waiting_for {
        WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
            Some(target_player(picks.remove(0)))
        }
        _ => None,
    };
    settle(&mut runner, &mut answer);
    play_until(&mut runner, at(P0, Phase::PostCombatMain), &mut answer);
    play_until(
        &mut runner,
        |runner| {
            quiet(runner)
                && runner.state().turn_number == 4
                && runner.state().phase == Phase::PreCombatMain
        },
        &mut answer,
    );
    play_until(&mut runner, at(P0, Phase::PostCombatMain), &mut answer);
    to_attack(&mut runner, P1);
    let declare = |attacks: Vec<(ObjectId, AttackTarget)>| GameAction::DeclareAttackers {
        attacks,
        bands: vec![],
    };
    assert!(copied(&runner).act(declare(vec![])).is_err());
    assert!(copied(&runner)
        .act(declare(vec![(old, AttackTarget::Player(P0))]))
        .is_err());
    attack(&mut runner, vec![(old, AttackTarget::Player(P2))]);
}

/// CR 702.43a + CR 702.44c: entra com um marcador por cor gasta e, ao morrer, passa os marcadores.
#[test]
fn arcbound_wanderer_moves_its_sunburst_counters() {
    for (colors, counters) in [
        (vec![ManaType::Red], 1),
        (vec![ManaType::Red, ManaType::Blue, ManaType::White], 3),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let wanderer = scenario
            .add_creature_to_hand(P0, "Arcbound Wanderer", 0, 0)
            .as_artifact_creature()
            .from_oracle_text_with_keywords(&["sunburst"], "Modular—Sunburst")
            .with_mana_cost(ManaCost::generic(6))
            .id();
        let golem = scenario
            .add_creature(P0, "Plain Golem", 1, 1)
            .as_artifact_creature()
            .id();
        let smash = scenario
            .add_spell_to_hand_from_oracle(P0, "Smash", true, "Destroy target creature.")
            .id();
        let mut runner = scenario.build();
        for color in &colors {
            give(&mut runner, P0, pool(*color, 6 / colors.len()));
        }
        cast(&mut runner, wanderer);
        settle(&mut runner, |_| None);
        let count = |runner: &GameRunner, id: ObjectId| {
            runner.state().objects[&id]
                .counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0)
        };
        assert_eq!(count(&runner, wanderer), counters);
        cast(&mut runner, smash);
        let mut aims = vec![wanderer, golem];
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                Some(target(aims.remove(0)))
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, wanderer), Zone::Graveyard);
        assert_eq!(count(&runner, golem), counters);
    }
}

// ---------------------------------------------------------------------------
// Bandas, paredes e mortos que voltam
// ---------------------------------------------------------------------------

/// CR 702.22c: só quem ataca na mesma banda ganha atropelar.
#[test]
fn urzas_engine_gives_trample_to_its_band() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let engine_card = scenario.add_creature_from_oracle(P0, "Urza's Engine", 1, 5, "Trample\n{3}: This creature gains banding until end of turn.\n{3}: Attacking creatures banded with this creature gain trample until end of turn.").id();
    let bander = scenario
        .add_creature_from_oracle(P0, "Band Member", 1, 1, "Banding")
        .id();
    let loner = scenario.add_vanilla(P0, 2, 2);
    let mut runner = scenario.build();
    give(&mut runner, P0, colorless(3));
    assert!(activate(&mut runner, engine_card, 0));
    settle(&mut runner, |_| None);
    to_attack(&mut runner, P0);
    let at_p1 = AttackTarget::Player(P1);
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(engine_card, at_p1), (bander, at_p1), (loner, at_p1)],
            bands: vec![vec![engine_card, bander]],
        })
        .expect("attacks in a band");
    give(&mut runner, P0, colorless(3));
    assert!(activate(&mut runner, engine_card, 1));
    settle(&mut runner, |_| None);
    let trample = |id: ObjectId| {
        runner.state().objects[&id].has_keyword(&engine::types::keywords::Keyword::Trample)
    };
    assert!(trample(engine_card) && trample(bander) && !trample(loner));
}

/// Só com outra parede, e nenhuma outra coisa, bloqueando o mesmo atacante.
#[test]
fn wall_of_caltrops_needs_only_walls_beside_it() {
    for (walls, others, bands) in [(0, 0, false), (1, 0, true), (1, 1, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let attacker = scenario.add_vanilla(P0, 3, 9);
        let caltrops = scenario.add_creature_from_oracle(P1, "Wall of Caltrops", 2, 1, "Defender\nWhenever this creature blocks a creature, if at least one other Wall creature is blocking that creature and no non-Wall creatures are blocking that creature, this creature gains banding until end of turn.").with_subtypes(vec!["Wall"]).id();
        let mut blocks = vec![(caltrops, attacker)];
        for _ in 0..walls {
            let wall = scenario
                .add_creature(P1, "Plain Wall", 0, 4)
                .with_subtypes(vec!["Wall"])
                .id();
            blocks.push((wall, attacker));
        }
        for _ in 0..others {
            blocks.push((scenario.add_vanilla(P1, 0, 4), attacker));
        }
        let mut runner = scenario.build();
        blocked_combat(&mut runner, &[attacker], blocks);
        settle(&mut runner, |_| None);
        let banding = runner.state().objects[&caltrops]
            .has_keyword(&engine::types::keywords::Keyword::Banding);
        assert_eq!(banding, bands, "{walls} {others}");
    }
}

/// CR 603.7a: a vítima volta do seu lado, e é sacrificada quando você perde o Vampiro.
#[test]
fn krovikan_vampire_raises_what_it_killed() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let vampire = scenario.add_creature_from_oracle(P0, "Krovikan Vampire", 3, 3, "At the beginning of each end step, if a creature dealt damage by this creature this turn died, put that card onto the battlefield under your control. Sacrifice it when you lose control of this creature.").id();
    let victim = scenario.add_creature(P1, "Bitten Bear", 2, 2).id();
    let bystander = scenario.add_creature(P2, "Other Bear", 2, 2).id();
    let smash = scenario
        .add_spell_to_hand_from_oracle(P0, "Smash", true, "Destroy target creature.")
        .id();
    let bounce = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Push Away",
            true,
            "Return target creature to its owner's hand.",
        )
        .id();
    let mut runner = scenario.build();
    blocked_combat(&mut runner, &[vampire], vec![(victim, vampire)]);
    play_until(&mut runner, at(P0, Phase::PostCombatMain), |_| None);
    cast(&mut runner, smash);
    let aim = |aimed: ObjectId| {
        move |runner: &GameRunner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(aimed)),
            _ => None,
        }
    };
    settle(&mut runner, aim(bystander));
    assert_eq!(zone(&runner, victim), Zone::Graveyard);
    play_until(&mut runner, at(P0, Phase::End), |_| None);
    assert_eq!(zone(&runner, victim), Zone::Battlefield);
    assert_eq!(runner.state().objects[&victim].controller, P0);
    assert_eq!(zone(&runner, bystander), Zone::Graveyard);
    cast(&mut runner, bounce);
    settle(&mut runner, aim(vampire));
    assert_eq!(zone(&runner, victim), Zone::Graveyard);
}

/// CR 118.12a: cada atacante sem voar é pago à parte; só quem bloqueia um não pago ganha iniciativa.
#[test]
fn tidal_flats_asks_for_each_attacker() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let flats = scenario.add_enchantment_from_oracle(P1, "Tidal Flats", "{U}{U}: For each attacking creature without flying, its controller may pay {1}. If that player doesn't, creatures you control blocking that creature gain first strike until end of turn.").id();
    let attackers = [
        scenario.add_vanilla(P0, 1, 1),
        scenario.add_vanilla(P0, 1, 1),
    ];
    let blockers = [
        scenario.add_vanilla(P1, 1, 1),
        scenario.add_vanilla(P1, 1, 1),
    ];
    let mut runner = scenario.build();
    blocked_combat(
        &mut runner,
        &attackers,
        vec![(blockers[0], attackers[0]), (blockers[1], attackers[1])],
    );
    play_until(
        &mut runner,
        |runner| quiet(runner) && runner.state().priority_player == P1,
        |_| None,
    );
    give(&mut runner, P1, pool(ManaType::Blue, 2));
    give(&mut runner, P0, colorless(2));
    assert!(activate(&mut runner, flats, 0));
    let mut asked = 0;
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::UnlessPayment { player, .. } => {
            assert_eq!(*player, P0);
            asked += 1;
            Some(GameAction::PayUnlessCost { pay: asked == 1 })
        }
        _ => None,
    });
    assert_eq!(asked, 2);
    let quick = blockers.map(|id| {
        runner.state().objects[&id].has_keyword(&engine::types::keywords::Keyword::FirstStrike)
    });
    assert_eq!(quick.iter().filter(|strikes| **strikes).count(), 1);
}

// ---------------------------------------------------------------------------
// A primeira mágica de cada turno seu
// ---------------------------------------------------------------------------

/// CR 702.132a: só a primeira mágica do turno tem ajuda, e os dois compram só se o outro pagou.
#[test]
fn yume_shares_the_first_spell_and_the_cards() {
    for helped in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_creature_from_oracle(P0, "Yume, Chronicler of Valor", 1, 2, "The first spell you cast during each of your turns has assist. When you cast that spell, if another player spent mana to cast it, you and that player each draw a card.");
        let spells: Vec<ObjectId> = (0..2)
            .map(|index| {
                scenario
                    .add_creature_to_hand(P0, &format!("Costly Bear {index}"), 2, 2)
                    .with_mana_cost(ManaCost::generic(3))
                    .id()
            })
            .collect();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(6));
        give(&mut runner, P2, colorless(6));
        let mut offers = 0;
        for spell in spells {
            cast(&mut runner, spell);
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::AssistChoosePlayer { .. } => {
                    offers += 1;
                    Some(GameAction::ChooseAssistPlayer {
                        player: helped.then_some(P2),
                    })
                }
                WaitingFor::AssistPayment { .. } => {
                    Some(GameAction::CommitAssistPayment { generic: 2 })
                }
                _ => None,
            });
        }
        assert_eq!(offers, 1);
        let drawn = |player: usize| runner.state().players[player].hand.len();
        let each = usize::from(helped);
        assert_eq!((drawn(0), drawn(1), drawn(2)), (each, 0, each));
    }
}

/// CR 702.85a: a cascata só existe na primeira mágica do turno com valor 2 ou mais.
#[test]
fn tardis_bay_gives_cascade_to_the_first_spell_of_two_or_more() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for index in 0..8 {
        scenario
            .add_creature_to_library_top(P0, &format!("Free Cub {index}"), 1, 1)
            .with_mana_cost(ManaCost::generic(0));
    }
    scenario.add_artifact_from_oracle(P0, "TARDIS Bay", "The first spell you cast during each of your turns with mana value 2 or greater has cascade.");
    let spells: Vec<ObjectId> = [1, 2, 3]
        .into_iter()
        .map(|cost| {
            scenario
                .add_creature_to_hand(P0, &format!("Bear of {cost}"), 2, 2)
                .with_mana_cost(ManaCost::generic(cost))
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    give(&mut runner, P0, colorless(6));
    let mut offers = Vec::new();
    for spell in spells {
        cast(&mut runner, spell);
        let mut here = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::CastOffer { .. } => {
                here += 1;
                offered(runner, |action| {
                    matches!(
                        action,
                        GameAction::CascadeChoice {
                            choice: engine::types::actions::CastChoice::Decline
                        }
                    )
                })
            }
            _ => None,
        });
        offers.push(here);
    }
    assert_eq!(offers, [0, 1, 0]);
}

/// CR 604.3 + CR 207.2c: o tamanho acompanha os terrenos, e cada terreno traz um Texugo.
#[test]
fn greensleeves_counts_lands_and_calls_badgers() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    for _ in 0..2 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    scenario.add_basic_land(P1, ManaColor::Green);
    let sorcerer = scenario.add_creature_from_oracle(P0, "Greensleeves, Maro-Sorcerer", 0, 0, "Protection from planeswalkers and from Wizards\nGreensleeves's power and toughness are each equal to the number of lands you control.\nLandfall — Whenever a land you control enters, create a 3/3 green Badger creature token.").id();
    let land = scenario.add_land_to_hand(P0, "Forest").id();
    let mut runner = scenario.build();
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::flush_layers(runner.state_mut());
    let size = |runner: &GameRunner| {
        let object = &runner.state().objects[&sorcerer];
        (object.power, object.toughness)
    };
    assert_eq!(size(&runner), (Some(2), Some(2)));
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("land");
    settle(&mut runner, |_| None);
    assert_eq!(size(&runner), (Some(3), Some(3)));
    let badgers = runner
        .state()
        .objects
        .values()
        .filter(|object| object.is_token && object.power == Some(3))
        .count();
    assert_eq!(badgers, 1);
}

/// CR 303.4 + CR 601.2f: a taxa e o gatilho só valem para o jogador encantado e o nome dito.
#[test]
fn curse_of_silence_taxes_and_hears_the_enchanted_player() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let curse = scenario.add_spell_to_hand_from_oracle(P0, "Curse of Silence", false, "Enchant player\nAs this Aura enters, choose a card name.\nSpells with the chosen name enchanted player casts cost {2} more to cast.\nWhenever enchanted player casts a spell with the chosen name, you may sacrifice this Aura. If you do, draw a card.").as_enchantment().with_subtypes(vec!["Aura"]).id();
    let words: Vec<ObjectId> = [P1, P2]
        .into_iter()
        .map(|player| {
            scenario
                .add_spell_to_hand_from_oracle(player, "Spoken Word", true, "You gain 1 life.")
                .with_mana_cost(ManaCost::generic(1))
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    runner.state_mut().all_card_names =
        std::sync::Arc::from(["Spoken Word".to_string(), "Other Word".to_string()]);
    cast(&mut runner, curse);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
            choice: "Spoken Word".to_string(),
        }),
        WaitingFor::TargetSelection { .. } => Some(target_player(P1)),
        _ => None,
    });
    assert_eq!(zone(&runner, curse), Zone::Battlefield);
    for (player, word, cost) in [(P2, words[1], 1), (P1, words[0], 3)] {
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == player,
            |_| None,
        );
        give(&mut runner, player, colorless(3));
        let hand = runner.state().players[0].hand.len();
        cast(&mut runner, word);
        let left = runner.state().players[player.0 as usize].mana_pool.total();
        assert_eq!(left, 3 - cost, "{player:?}");
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        });
        let heard = player == P1;
        assert_eq!(
            runner.state().players[0].hand.len() - hand,
            usize::from(heard)
        );
        assert_eq!(zone(&runner, curse) == Zone::Graveyard, heard);
    }
}

// ---------------------------------------------------------------------------
// Visita com escolha
// ---------------------------------------------------------------------------

/// CR 702.159a + CR 700.2b: a visita pergunta o modo; o segundo só dá voo se um Balão sai.
#[test]
fn balloon_stand_asks_which_way_to_visit() {
    for (mode, balloons) in [(0, 0), (1, 1), (1, 0)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::Draw);
        libraries(&mut scenario, &[P0, P1, P2]);
        let walker = scenario.add_creature(P0, "Walker", 2, 2).id();
        for _ in 0..balloons {
            scenario
                .add_creature(P0, "Balloon", 1, 1)
                .with_subtypes(vec!["Balloon"]);
        }
        let mut runner = scenario.build();
        let text = "Visit — Choose one.\n• Create a 1/1 red Balloon creature token with flying.\n• Sacrifice a Balloon. If you do, target creature gains flying until end of turn.";
        let parsed = engine::parser::oracle::parse_oracle_text(
            text,
            "Balloon Stand",
            &[],
            &[],
            &["Attraction".to_string()],
        );
        let face = engine::types::card::CardFace {
            name: "Balloon Stand".to_string(),
            card_type: CardType {
                core_types: vec![CoreType::Artifact],
                subtypes: vec!["Attraction".to_string()],
                supertypes: vec![],
            },
            abilities: parsed.abilities,
            triggers: parsed.triggers,
            attraction_lights: vec![1, 2, 3, 4, 5, 6],
            ..Default::default()
        };
        engine::game::deck_loading::create_attraction_deck_card(runner.state_mut(), &face, P0);
        engine::game::attractions::open_attractions(runner.state_mut(), P0, 1, &mut Vec::new())
            .expect("open");
        let mut asked = 0;
        play_until(
            &mut runner,
            |runner| runner.state().phase == Phase::PreCombatMain && quiet(runner),
            |runner| match &runner.state().waiting_for {
                WaitingFor::AbilityModeChoice { .. } => {
                    asked += 1;
                    Some(GameAction::SelectModes {
                        indices: vec![mode],
                    })
                }
                WaitingFor::TriggerTargetSelection { .. } => Some(target(walker)),
                _ => None,
            },
        );
        assert_eq!(asked, 1);
        let count = runner
            .state()
            .battlefield
            .iter()
            .filter(|id| {
                runner.state().objects[id]
                    .card_types
                    .subtypes
                    .iter()
                    .any(|subtype| subtype == "Balloon")
            })
            .count();
        assert_eq!(count, usize::from(mode == 0));
        let flies = runner.state().objects[&walker]
            .keywords
            .contains(&engine::types::keywords::Keyword::Flying);
        assert_eq!(flies, balloons == 1);
    }
}

// ---------------------------------------------------------------------------
// Auras e cards separados por dono, e cards que o custo moveu
// ---------------------------------------------------------------------------

/// CR 608.2c: as suas voltam para a mão; o que sobra das mesmas três descrições é destruído, e o
/// resto das mesas não é tocado.
#[test]
fn remove_enchantments_keeps_yours_and_destroys_the_rest() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let sweep = scenario.add_spell_to_hand_from_oracle(P0, "Remove Enchantments", true, "Return to your hand all enchantments you both own and control, all Auras you own attached to permanents you control, and all Auras you own attached to attacking creatures your opponents control. Then destroy all other enchantments you control, all other Auras attached to permanents you control, and all other Auras attached to attacking creatures your opponents control.").id();
    let mine = scenario
        .add_enchantment_from_oracle(P0, "Quiet Shrine", "")
        .id();
    let theirs = scenario
        .add_enchantment_from_oracle(P1, "Loud Shrine", "")
        .id();
    let host = scenario.add_vanilla(P0, 2, 2);
    let other_host = scenario.add_vanilla(P1, 2, 2);
    let curse = scenario
        .add_enchantment_from_oracle(P1, "Heavy Chain", "Enchant creature")
        .with_subtypes(vec!["Aura"])
        .id();
    let distant = scenario
        .add_enchantment_from_oracle(P2, "Far Chain", "Enchant creature")
        .with_subtypes(vec!["Aura"])
        .id();
    let mut runner = scenario.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), curse, host);
    engine::game::effects::attach::attach_to(runner.state_mut(), distant, other_host);
    cast(&mut runner, sweep);
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, mine), Zone::Hand);
    assert_eq!(zone(&runner, curse), Zone::Graveyard);
    assert_eq!(zone(&runner, theirs), Zone::Battlefield);
    assert_eq!(zone(&runner, distant), Zone::Battlefield);
}

/// CR 701.40a: um dos dois vira uma 2/2 virada para baixo; o outro fica em cima ou vai para baixo.
#[test]
fn write_into_being_manifests_one_and_places_the_other() {
    for keep_on_top in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let second = scenario.add_card_to_library_top(P0, "Second Card");
        let first = scenario.add_card_to_library_top(P0, "First Card");
        let spell = scenario.add_spell_to_hand_from_oracle(P0, "Write into Being", false, "Look at the top two cards of your library. Manifest one of those cards, then put the other on the top or bottom of your library.").id();
        let mut runner = scenario.build();
        cast(&mut runner, spell);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::DigChoice { cards, .. } if cards.len() == 2 => {
                Some(GameAction::SelectCards {
                    cards: vec![second],
                })
            }
            WaitingFor::DigChoice { cards, .. } => {
                assert_eq!(cards[..], [first]);
                Some(GameAction::SelectCards {
                    cards: if keep_on_top { vec![first] } else { vec![] },
                })
            }
            _ => None,
        });
        let made = &runner.state().objects[&second];
        assert_eq!(made.zone, Zone::Battlefield);
        assert_eq!((made.face_down, made.power), (true, Some(2)));
        let library = &runner.state().players[0].library;
        let at = if keep_on_top {
            library.front()
        } else {
            library.back()
        };
        assert_eq!(at, Some(&first));
    }
}

/// CR 707.2: o veículo vira a criatura exilada até o fim do turno, e segue veículo artefato.
#[test]
fn dermotaxi_becomes_the_creature_it_exiled() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let corpse = scenario
        .add_creature_to_graveyard(P1, "Buried Giant", 6, 7)
        .id();
    let taxi = scenario
        .add_artifact_to_hand_from_oracle(P0, "Dermotaxi", "Imprint — As this Vehicle enters, exile a creature card from a graveyard.\nTap two untapped creatures you control: Until end of turn, this Vehicle becomes a copy of the exiled card, except it's a Vehicle artifact in addition to its other types.")
        .with_subtypes(vec!["Vehicle"])
        .id();
    let crew = [
        scenario.add_vanilla(P0, 1, 1),
        scenario.add_vanilla(P0, 1, 1),
    ];
    let mut runner = scenario.build();
    cast(&mut runner, taxi);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::EffectZoneChoice { .. } | WaitingFor::ChooseFromZoneChoice { .. } => {
            Some(GameAction::SelectCards {
                cards: vec![corpse],
            })
        }
        _ => None,
    });
    assert_eq!(zone(&runner, corpse), Zone::Exile);
    assert!(activate(&mut runner, taxi, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::PayCost { .. } => Some(GameAction::SelectCards {
            cards: crew.to_vec(),
        }),
        _ => None,
    });
    let object = &runner.state().objects[&taxi];
    assert_eq!((object.power, object.toughness), (Some(6), Some(7)));
    for core_type in [CoreType::Creature, CoreType::Artifact] {
        assert!(object.card_types.core_types.contains(&core_type));
    }
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    assert!(!runner.state().objects[&taxi]
        .card_types
        .core_types
        .contains(&CoreType::Creature));
}

/// CR 612.2: toda palavra de cor vira a escolhida, nas permanentes de todos.
#[test]
fn swirl_the_mists_makes_every_color_word_the_chosen_one() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let mists = scenario.add_enchantment_to_hand_from_oracle(P0, "Swirl the Mists", "As this enchantment enters, choose a color word.\nAll instances of color words in the text of spells and permanents are changed to the chosen color word.").id();
    scenario.add_enchantment_from_oracle(P1, "White Banner", "White creatures get +1/+1.");
    let pale = scenario
        .add_creature(P2, "Pale Bear", 2, 2)
        .with_color(vec![ManaColor::White])
        .id();
    let ember = scenario
        .add_creature(P2, "Ember Bear", 2, 2)
        .with_color(vec![ManaColor::Red])
        .id();
    let mut runner = scenario.build();
    let sizes = |runner: &mut GameRunner| {
        engine::game::layers::flush_layers(runner.state_mut());
        [pale, ember].map(|id| runner.state().objects[&id].power)
    };
    runner.state_mut().layers_dirty.mark_full();
    assert_eq!(sizes(&mut runner), [Some(3), Some(2)]);
    cast(&mut runner, mists);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
            choice: "Red".to_string(),
        }),
        _ => None,
    });
    assert_eq!(sizes(&mut runner), [Some(2), Some(3)]);
}

/// CR 608.2h: a resistência fica fixada na resolução, e dura.
#[test]
fn sentinel_hardens_against_what_it_fights() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let beast = scenario.add_vanilla(P0, 5, 4);
    let bystander = scenario.add_vanilla(P0, 9, 9);
    let sentinel = scenario.add_creature_from_oracle(P1, "Sentinel", 1, 1, "{0}: This creature's base toughness becomes equal to 1 plus the power of target creature blocking or blocked by this creature. (This effect lasts indefinitely.)").id();
    let mut runner = scenario.build();
    blocked_combat(&mut runner, &[beast], vec![(sentinel, beast)]);
    play_until(
        &mut runner,
        |runner| quiet(runner) && runner.state().priority_player == P1,
        |_| None,
    );
    assert!(activate(&mut runner, sentinel, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => {
            assert!(offered(runner, |a| *a == target(bystander)).is_none());
            Some(target(beast))
        }
        _ => None,
    });
    assert_eq!(runner.state().objects[&sentinel].toughness, Some(6));
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    assert_eq!(zone(&runner, sentinel), Zone::Battlefield);
    assert_eq!(runner.state().objects[&sentinel].toughness, Some(6));
}

/// CR 608.2h: a vida ganha para na quantidade de {B} gasta no X.
#[test]
fn soul_burn_gains_no_more_than_the_black_mana_spent_on_x() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let burn = scenario.add_spell_to_hand_from_oracle(P0, "Soul Burn", false, "Spend only black and/or red mana on X.\nSoul Burn deals X damage to any target. You gain life equal to the damage dealt, but not more than the amount of {B} spent on X, the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                engine::types::mana::ManaCostShard::X,
                engine::types::mana::ManaCostShard::Black,
            ],
            generic: 2,
        })
        .id();
    let mut runner = scenario.build();
    give(&mut runner, P0, colorless(2));
    give(&mut runner, P0, pool(ManaType::Black, 3));
    give(&mut runner, P0, pool(ManaType::Red, 2));
    cast(&mut runner, burn);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 4 }),
        WaitingFor::TargetSelection { .. } => Some(target_player(P2)),
        WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
        _ => None,
    });
    assert_eq!(runner.life(P2), 16);
    assert_eq!(runner.life(P0), 22);
}

/// CR 603.2c: cada card que um oponente fez você descartar volta; os que você descartou não.
#[test]
fn pure_intentions_returns_what_an_opponent_made_you_discard() {
    for forced in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let vow = scenario.add_spell_to_hand_from_oracle(P0, "Pure Intentions", true, "Whenever a spell or ability an opponent controls causes you to discard cards this turn, return those cards from your graveyard to your hand.\nWhen a spell or ability an opponent controls causes you to discard this card, return this card from your graveyard to your hand at the beginning of the next end step.").id();
        let held = ["Held Card", "Kept Card"].map(|name| scenario.add_card_to_hand(P0, name));
        let caster = if forced { P1 } else { P0 };
        let rot = scenario
            .add_spell_to_hand_from_oracle(
                caster,
                "Mind Rot",
                true,
                "Target player discards two cards.",
            )
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, vow);
        settle(&mut runner, |_| None);
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == caster,
            |_| None,
        );
        cast(&mut runner, rot);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target_player(P0)),
            WaitingFor::DiscardChoice { .. } => Some(GameAction::SelectCards {
                cards: held.to_vec(),
            }),
            WaitingFor::OrderTriggers { triggers, .. } => Some(GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            }),
            _ => None,
        });
        let end = if forced { Zone::Hand } else { Zone::Graveyard };
        for card in held {
            assert_eq!(zone(&runner, card), end);
        }
    }
}

/// CR 608.2k: só anula a mágica com o nome do card posto no cemitério como custo.
#[test]
fn jesters_scepter_counters_only_the_spent_name() {
    for same in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        for name in [
            "Buried Word",
            "Spoken Word",
            "Filler A",
            "Filler B",
            "Filler C",
        ] {
            scenario.add_card_to_library_top(P1, name);
        }
        let scepter = scenario
            .add_artifact_to_hand_from_oracle(P0, "Jester's Scepter", "When this artifact enters, exile the top five cards of target player's library face down. You may look at those cards for as long as they remain exiled.\n{2}, {T}, Put a card exiled with this artifact into its owner's graveyard: Counter target spell if it has the same name as that card.")
            .id();
        let word = scenario
            .add_spell_to_hand_from_oracle(P1, "Spoken Word", true, "You gain 1 life.")
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, scepter);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                Some(target_player(P1))
            }
            _ => None,
        });
        let spent = runner
            .state()
            .exile
            .iter()
            .copied()
            .find(|id| (runner.state().objects[id].name == "Spoken Word") == same)
            .expect("exiled");
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == P1,
            |_| None,
        );
        cast(&mut runner, word);
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
            |_| None,
        );
        give(&mut runner, P0, colorless(2));
        assert!(activate(&mut runner, scepter, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::PayCost { .. } => Some(GameAction::SelectCards { cards: vec![spent] }),
            WaitingFor::TargetSelection { .. } => Some(target(word)),
            _ => None,
        });
        assert_eq!(zone(&runner, spent), Zone::Graveyard);
        assert_eq!(runner.life(P1), if same { 20 } else { 21 });
    }
}

/// CR 107.1c: qualquer número de criaturas, somando o poder; todas vão para o exílio com a espada.
#[test]
fn sword_of_the_ages_throws_the_whole_team() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let sword = scenario.add_artifact_from_oracle(P0, "Sword of the Ages", "This artifact enters tapped.\n{T}, Sacrifice this artifact and any number of creatures you control: This artifact deals X damage to any target, where X is the total power of the creatures sacrificed this way, then exile this artifact and those creature cards.").id();
    let team = [
        scenario.add_vanilla(P0, 3, 1),
        scenario.add_vanilla(P0, 4, 1),
    ];
    let stays = scenario.add_vanilla(P0, 2, 2);
    let mut runner = scenario.build();
    assert!(activate(&mut runner, sword, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::PayCost { .. } => Some(GameAction::SelectCards {
            cards: team.to_vec(),
        }),
        WaitingFor::TargetSelection { .. } => Some(target_player(P2)),
        _ => None,
    });
    assert_eq!(runner.life(P2), 13);
    for id in [sword, team[0], team[1]] {
        assert_eq!(zone(&runner, id), Zone::Exile);
    }
    assert_eq!(zone(&runner, stays), Zone::Battlefield);
}

/// CR 603.10a: o equipamento da criatura que morreu passa para ele, se você quiser.
#[test]
fn rhuk_takes_the_equipment_of_the_fallen() {
    for accept in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let rhuk = scenario.add_creature_from_oracle(P0, "Rhuk, Hexgold Nabber", 2, 2, "Trample, haste\nWhenever an equipped creature you control other than Rhuk attacks or dies, you may attach all Equipment attached to that creature to Rhuk.").id();
        let bearer = scenario.add_vanilla(P0, 1, 1);
        let blades: Vec<ObjectId> = (0..2)
            .map(|index| {
                scenario
                    .add_artifact_from_oracle(P0, &format!("Blade {index}"), "Equip {1}")
                    .with_subtypes(vec!["Equipment"])
                    .id()
            })
            .collect();
        let idle = scenario
            .add_artifact_from_oracle(P0, "Idle Blade", "Equip {1}")
            .with_subtypes(vec!["Equipment"])
            .id();
        let smash = scenario
            .add_spell_to_hand_from_oracle(P1, "Smash", true, "Destroy target creature.")
            .id();
        let mut runner = scenario.build();
        for blade in &blades {
            engine::game::effects::attach::attach_to(runner.state_mut(), *blade, bearer);
        }
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == P1,
            |_| None,
        );
        cast(&mut runner, smash);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(bearer)),
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept })
            }
            _ => None,
        });
        let on_rhuk = Some(engine::game::game_object::AttachTarget::Object(rhuk));
        for blade in &blades {
            let host = runner.state().objects[blade].attached_to;
            assert_eq!(host == on_rhuk, accept);
        }
        assert_eq!(runner.state().objects[&idle].attached_to, None);
    }
}

/// CR 111.11 + CR 701.15b: o Baneslayer virado entra para o oponente alvo, incitado para sempre.
#[test]
fn balefang_hands_a_goaded_angel_to_an_opponent() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let balefang = scenario.add_creature_to_hand_from_oracle(P0, "Balefang the Unslayable", 6, 6, "Flying, trample, protection from Angels and from Archons\nPlayers can't gain life.\nWhen Balefang enters, target opponent creates a tapped Baneslayer Angel token. The token is goaded for the rest of the game.").id();
    let mut runner = scenario.build();
    runner.state_mut().card_face_registry = std::sync::Arc::new(
        [(
            "baneslayer angel".to_string(),
            engine::types::card::CardFace {
                name: "Baneslayer Angel".to_string(),
                card_type: CardType {
                    core_types: vec![CoreType::Creature],
                    subtypes: vec!["Angel".to_string()],
                    ..Default::default()
                },
                power: Some(engine::types::ability::PtValue::Fixed(5)),
                toughness: Some(engine::types::ability::PtValue::Fixed(5)),
                ..Default::default()
            },
        )]
        .into_iter()
        .collect(),
    );
    cast(&mut runner, balefang);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
            Some(target_player(P2))
        }
        _ => None,
    });
    let angel = runner
        .state()
        .objects
        .values()
        .find(|object| object.is_token)
        .expect("angel");
    assert_eq!(angel.name, "Baneslayer Angel");
    assert_eq!((angel.controller, angel.tapped), (P2, true));
    let angel = angel.id;
    play_until(&mut runner, at(P2, Phase::PreCombatMain), |_| None);
    to_attack(&mut runner, P2);
    let declare = |attacks: Vec<(ObjectId, AttackTarget)>| GameAction::DeclareAttackers {
        attacks,
        bands: vec![],
    };
    assert!(copied(&runner).act(declare(vec![])).is_err());
    assert!(copied(&runner)
        .act(declare(vec![(angel, AttackTarget::Player(P0))]))
        .is_err());
    attack(&mut runner, vec![(angel, AttackTarget::Player(P1))]);
}

/// CR 702.167a: dois materiais quaisquer não bastam; têm que ter um tipo de card em comum.
#[test]
fn eye_of_ojer_taq_crafts_with_a_shared_type() {
    for shared in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let eye = scenario
            .add_artifact_to_hand_from_oracle(P0, "Eye of Ojer Taq", "")
            .from_oracle_text_with_keywords(
                &["craft"],
                "{T}: Add one mana of any color.\nCraft with two that share a card type {6}",
            )
            .id();
        let first = scenario
            .add_creature_to_graveyard(P0, "Old Bear", 2, 2)
            .id();
        let second = if shared {
            scenario
                .add_creature_to_graveyard(P0, "Old Wolf", 2, 2)
                .id()
        } else {
            scenario.add_spell_to_graveyard(P0, "Old Word", true).id()
        };
        let mut runner = scenario.build();
        cast(&mut runner, eye);
        settle(&mut runner, |_| None);
        give(&mut runner, P0, colorless(6));
        let craft = (0..4).find(|index| {
            offered(&runner, |action| {
                matches!(action, GameAction::ActivateAbility { source_id, ability_index, .. }
                    if *source_id == eye && ability_index == index && *index > 0)
            })
            .is_some()
        });
        assert_eq!(craft.is_some(), shared);
        let Some(craft) = craft else {
            continue;
        };
        assert!(activate(&mut runner, eye, craft));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::PayCost { .. } => Some(GameAction::SelectCards {
                cards: vec![first, second],
            }),
            _ => None,
        });
        assert_eq!(
            [first, second].map(|id| zone(&runner, id)),
            [Zone::Exile; 2]
        );
    }
}

/// CR 107.4h: só mana de fonte da neve, e só de uma cor da mágica.
#[test]
fn boreal_outrider_wants_snow_mana_of_the_spells_color() {
    for (land_color, snow, grows) in [
        (ManaColor::Green, true, true),
        (ManaColor::Green, false, false),
        (ManaColor::Red, true, false),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_creature_from_oracle(P0, "Boreal Outrider", 3, 2, "Whenever you cast a creature spell, if {S} of any of that spell's colors was spent to cast it, that creature enters with an additional +1/+1 counter on it.");
        let land = scenario.add_basic_land(P0, land_color);
        let bear = scenario
            .add_creature_to_hand(P0, "Green Bear", 2, 2)
            .with_mana_cost(ManaCost::generic(1))
            .with_color(vec![ManaColor::Green])
            .id();
        let mut runner = scenario.build();
        if snow {
            let land = runner.state_mut().objects.get_mut(&land).unwrap();
            land.card_types.supertypes.push(Supertype::Snow);
            land.base_card_types = land.card_types.clone();
        }
        cast(&mut runner, bear);
        settle(&mut runner, |_| None);
        assert!(tapped(&runner, land));
        let object = &runner.state().objects[&bear];
        assert_eq!(object.zone, Zone::Battlefield);
        let counters = object
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0);
        assert_eq!(counters, u32::from(grows), "{land_color:?} {snow}");
    }
}

/// CR 701.14a: cada um põe a sua criatura em jogo, e as duas lutam; com uma só, ninguém luta.
#[test]
fn guild_feud_makes_the_two_newcomers_fight() {
    for both in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_enchantment_from_oracle(P0, "Guild Feud", "At the beginning of your upkeep, target opponent reveals the top three cards of their library, may put a creature card from among them onto the battlefield, then puts the rest into their graveyard. You do the same with the top three cards of your library. If two creatures are put onto the battlefield this way, those creatures fight each other.");
        libraries(&mut scenario, &[P0, P1, P2]);
        let theirs = scenario
            .add_creature_to_library_top(P2, "Small Rival", 2, 2)
            .id();
        // Comprado por ele no turno dele, antes da manutenção que interessa.
        scenario.add_card_to_library_top(P2, "Drawn Card");
        let mine = scenario
            .add_creature_to_library_top(P0, "Large Champion", 4, 4)
            .id();
        let mut runner = scenario.build();
        let mut choosers = vec![];
        play_until(&mut runner, at(P0, Phase::Draw), |runner| {
            match &runner.state().waiting_for {
                WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                    Some(target_player(P2))
                }
                WaitingFor::DigChoice { player, .. } => {
                    choosers.push(*player);
                    let cards = if *player == P2 {
                        vec![theirs]
                    } else if both {
                        vec![mine]
                    } else {
                        vec![]
                    };
                    Some(GameAction::SelectCards { cards })
                }
                _ => None,
            }
        });
        assert_eq!(choosers, [P2, P0]);
        assert_eq!(runner.state().objects[&theirs].owner, P2);
        assert_eq!(zone(&runner, theirs) == Zone::Graveyard, both);
        assert_eq!(zone(&runner, mine) == Zone::Battlefield, both);
        assert_eq!(
            runner.state().objects[&mine].damage_marked,
            if both { 2 } else { 0 }
        );
    }
}

// ---------------------------------------------------------------------------
// Permanentes de um jogador que não desviram no próximo desvirar dele
// ---------------------------------------------------------------------------

/// CR 502.3 + CR 611.2c: só o jogador alvo, só os tipos nomeados e só o próximo desvirar dele.
#[test]
fn target_players_permanents_skip_only_their_next_untap() {
    let cases: [(&str, &str, bool, [bool; 3]); 4] = [
        (
            "Exhaustion",
            "Creatures and lands target opponent controls don't untap during their next untap step.",
            false,
            [true, true, false],
        ),
        (
            "Icebreaker Kraken",
            "When this creature enters, artifacts and creatures target opponent controls don't untap during that player's next untap step.",
            true,
            [true, false, true],
        ),
        (
            "Mana Vapors",
            "Lands target player controls don't untap during their next untap step.",
            false,
            [false, true, false],
        ),
        (
            "Misstep",
            "Creatures target player controls don't untap during that player's next untap step.",
            false,
            [true, false, false],
        ),
    ];
    for (name, text, creature, held) in cases {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let card = if creature {
            scenario
                .add_creature_to_hand_from_oracle(P0, name, 8, 8, text)
                .id()
        } else {
            scenario
                .add_spell_to_hand_from_oracle(P0, name, false, text)
                .id()
        };
        let permanents = [P1, P2].map(|player| {
            [
                scenario.add_vanilla(player, 1, 1),
                scenario.add_basic_land(player, ManaColor::Green),
                scenario
                    .add_artifact_from_oracle(player, "Plain Relic", "")
                    .id(),
            ]
        });
        let mut runner = scenario.build();
        for id in permanents.iter().flatten() {
            runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
        }
        cast(&mut runner, card);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                Some(target_player(P1))
            }
            _ => None,
        });
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        assert_eq!(permanents[0].map(|id| tapped(&runner, id)), held, "{name}");
        play_until(&mut runner, at(P2, Phase::PreCombatMain), |_| None);
        assert_eq!(
            permanents[1].map(|id| tapped(&runner, id)),
            [false; 3],
            "{name}"
        );
        play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        assert_eq!(
            permanents[0].map(|id| tapped(&runner, id)),
            [false; 3],
            "{name}"
        );
    }
}

/// CR 509.3c: cada criatura que bloqueia a Ordem encolhe; a que bloqueia outra, não.
#[test]
fn order_of_the_alabaster_host_shrinks_only_its_blockers() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let order = scenario.add_creature_from_oracle(P0, "Order of the Alabaster Host", 2, 1, "Whenever this creature becomes blocked by a creature, the blocking creature gets -1/-1 until end of turn.").id();
    let other = scenario.add_vanilla(P0, 2, 2);
    let guards = [0; 3].map(|_| scenario.add_vanilla(P1, 3, 3));
    let mut runner = scenario.build();
    blocked_combat(
        &mut runner,
        &[order, other],
        vec![(guards[0], order), (guards[1], order), (guards[2], other)],
    );
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::OrderTriggers { triggers, .. } => Some(GameAction::OrderTriggers {
            order: (0..triggers.len()).collect(),
        }),
        _ => None,
    });
    let power = |id: ObjectId| runner.state().objects[&id].power;
    assert_eq!(guards.map(power), [Some(2), Some(2), Some(3)]);
    assert_eq!(power(order), Some(2));
}

// ---------------------------------------------------------------------------
// Marcadores do tamanho do que a muralha segurou
// ---------------------------------------------------------------------------

/// CR 601.2c + CR 502.3: a criatura que a muralha bloqueou recebe tantos marcadores quanto o
/// poder dela e só volta a desvirar quando o último sai.
#[test]
fn glyph_of_delusion_holds_what_the_wall_blocked() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let attackers = [
        scenario.add_vanilla(P0, 2, 9),
        scenario.add_vanilla(P0, 1, 9),
    ];
    let wall = scenario
        .add_creature(P1, "Plain Wall", 0, 9)
        .with_subtypes(vec!["Wall"])
        .id();
    let glyph = scenario.add_spell_to_hand_from_oracle(P1, "Glyph of Delusion", true, "Put X glyph counters on target creature that target Wall blocked this turn, where X is the power of that blocked creature. The creature gains \"This creature doesn't untap during your untap step if it has a glyph counter on it\" and \"At the beginning of your upkeep, remove a glyph counter from this creature.\"").id();
    let mut runner = scenario.build();
    blocked_combat(&mut runner, &attackers, vec![(wall, attackers[0])]);
    play_until(
        &mut runner,
        |runner| quiet(runner) && runner.state().priority_player == P1,
        |_| None,
    );
    cast(&mut runner, glyph);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => {
            if offered(runner, |a| *a == target(wall)).is_some() {
                return Some(target(wall));
            }
            assert!(offered(runner, |a| *a == target(attackers[1])).is_none());
            Some(target(attackers[0]))
        }
        _ => None,
    });
    let glyphs = |runner: &GameRunner| {
        runner.state().objects[&attackers[0]]
            .counters
            .get(&CounterType::Generic("glyph".to_string()))
            .copied()
            .unwrap_or(0)
    };
    assert_eq!(glyphs(&runner), 2);
    for (left, held) in [(1, true), (0, true), (0, false)] {
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
        assert_eq!(glyphs(&runner), left);
        assert_eq!(tapped(&runner, attackers[0]), held);
        assert!(!tapped(&runner, attackers[1]));
    }
}

// ---------------------------------------------------------------------------
// "Landwalk of the chosen type"
// ---------------------------------------------------------------------------

/// CR 702.14c: só não pode ser bloqueada se o defensor tem um terreno da neve do tipo dito; e a
/// criatura volta para a mão no fim do turno.
#[test]
fn barbarian_guides_walks_through_snow_lands_of_the_chosen_type() {
    for (said, snow, blockable) in [
        ("Forest", true, false),
        ("Forest", false, true),
        ("Island", true, true),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let guides = scenario.add_creature_from_oracle(P0, "Barbarian Guides", 1, 2, "{2}{R}, {T}: Choose a land type. Target creature you control gains snow landwalk of the chosen type until end of turn. Return that creature to its owner's hand at the beginning of the next end step.").id();
        let walker = scenario.add_vanilla(P0, 2, 2);
        let guard = scenario.add_vanilla(P1, 2, 2);
        let land = scenario.add_basic_land(P1, ManaColor::Green);
        let mut runner = scenario.build();
        if snow {
            let land = runner.state_mut().objects.get_mut(&land).unwrap();
            land.card_types.supertypes.push(Supertype::Snow);
            land.base_card_types = land.card_types.clone();
        }
        give(&mut runner, P0, pool(ManaType::Red, 3));
        assert!(activate(&mut runner, guides, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(walker)),
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: said.to_string(),
            }),
            _ => None,
        });
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(walker, AttackTarget::Player(P1))]);
        assert_eq!(
            may_block(&mut runner, vec![(guard, walker)]),
            blockable,
            "{said} {snow}"
        );
        play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
        assert_eq!(zone(&runner, walker), Zone::Hand);
    }
}

/// CR 702.14a: o tipo escolhido ao entrar vale para a criatura encantada.
#[test]
fn travelers_cloak_walks_the_type_chosen_as_it_entered() {
    for (said, blockable) in [("Forest", false), ("Island", true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let cloak = scenario.add_spell_to_hand_from_oracle(P0, "Traveler's Cloak", false, "Enchant creature\nAs this Aura enters, choose a land type.\nWhen this Aura enters, draw a card.\nEnchanted creature has landwalk of the chosen type.").as_enchantment().with_subtypes(vec!["Aura"]).id();
        let walker = scenario.add_vanilla(P0, 2, 2);
        let guard = scenario.add_vanilla(P1, 2, 2);
        scenario.add_basic_land(P1, ManaColor::Green);
        let mut runner = scenario.build();
        cast(&mut runner, cloak);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(walker)),
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: said.to_string(),
            }),
            _ => None,
        });
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(walker, AttackTarget::Player(P1))]);
        assert_eq!(
            may_block(&mut runner, vec![(guard, walker)]),
            blockable,
            "{said}"
        );
    }
}

/// CR 115.7a: o Dragão manda para outra criatura só a mágica que mira nele, e só nele.
#[test]
fn quicksilver_dragon_sends_the_spell_to_another_creature() {
    for at_dragon in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let bolt = scenario
            .add_spell_to_hand_from_oracle(P0, "Small Bolt", true, BOLT)
            .id();
        let dragon = scenario.add_creature_from_oracle(P0, "Quicksilver Dragon", 3, 3, "Flying\n{U}: If target spell has only one target and that target is this creature, change that spell's target to another creature.\nMorph {4}{U}").id();
        let first = scenario.add_vanilla(P1, 2, 2);
        let second = scenario.add_vanilla(P2, 2, 2);
        let mut runner = scenario.build();
        bolt_at(
            &mut runner,
            bolt,
            target(if at_dragon { dragon } else { first }),
        );
        give(&mut runner, P0, pool(ManaType::Blue, 1));
        assert!(activate(&mut runner, dragon, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(bolt)),
            WaitingFor::RetargetChoice { .. } => Some(GameAction::RetargetSpell {
                new_targets: vec![Some(TargetRef::Object(second))],
            }),
            _ => None,
        });
        assert_eq!(zone(&runner, dragon), Zone::Battlefield);
        assert_eq!(zone(&runner, second) == Zone::Graveyard, at_dragon);
        assert_eq!(zone(&runner, first) == Zone::Graveyard, !at_dragon);
    }
}
