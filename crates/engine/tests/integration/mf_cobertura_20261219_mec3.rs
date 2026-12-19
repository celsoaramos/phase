//! Cobertura do motor, bloco mec3 (sessão manual de 19/12/2026): mais cartas
//! que ficaram bloqueadas por falta de peça no motor. Cada correção tem um
//! teste que joga a carta e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::{CardId, ObjectId};
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn give_mana(runner: &mut GameRunner, player: PlayerId, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[player.0 as usize].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId) -> Result<(), String> {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

/// Responde os prompts com `pick` (ou a primeira ação legal) e passa a
/// prioridade até a pilha esvaziar.
fn drive(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameRunner, &[GameAction]) -> Option<GameAction>,
) {
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::GameOver { .. }) {
            break;
        }
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            let result = runner
                .act(GameAction::PassPriority)
                .expect("passa a prioridade");
            if std::env::var("MF_DEBUG").is_ok() {
                println!("PASS EVENTS {:?}", result.events);
            }
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        if std::env::var("MF_DEBUG").is_ok() {
            println!("WAIT {waiting:?}\nACTIONS {actions:?}");
        }
        let action = pick(runner, &actions).or_else(|| actions.first().cloned());
        let Some(action) = action else { break };
        let result = runner.act(action).expect("responde o prompt");
        if std::env::var("MF_DEBUG").is_ok() {
            println!("EVENTS {:?}", result.events);
        }
    }
}

/// Passa o turno sem atacar nem bloquear até a manutenção do turno seguinte.
fn advance_to_next_upkeep(runner: &mut GameRunner) {
    let turn = runner.state().turn_number;
    for _ in 0..80 {
        let state = runner.state();
        if state.turn_number > turn && state.phase == Phase::Upkeep {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: Vec::new(),
                bands: Vec::new(),
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("prompt inesperado ao passar o turno: {other:?}"),
        };
        runner.act(action).expect("o turno avança");
    }
    panic!("não chegou à manutenção do turno seguinte");
}

// ---------------------------------------------------------------------------
// Reins of Power
// ---------------------------------------------------------------------------

const REINS_OF_POWER: &str = "Untap all creatures you control and all creatures target opponent controls. You and that opponent each gain control of all creatures the other controls until end of turn. Those creatures gain haste until end of turn.";

/// P0 conjura Reins of Power mirando P1, com `mine` criaturas viradas de P0 e
/// `theirs` de P1. Devolve, por criatura (de P0 primeiro), o controlador, se
/// está desvirada e se tem ímpeto.
fn reins_of_power(mine: usize, theirs: usize) -> Vec<(PlayerId, bool, bool)> {
    reins_of_power_at(mine, theirs, false)
}

/// Igual a `reins_of_power`, e com `next_turn` avança até a manutenção do
/// turno seguinte antes de ler o estado.
fn reins_of_power_at(mine: usize, theirs: usize, next_turn: bool) -> Vec<(PlayerId, bool, bool)> {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let mut ids: Vec<ObjectId> = (0..mine)
        .map(|i| s.add_creature(P0, &format!("Minha {i}"), 2, 2).id())
        .collect();
    ids.extend((0..theirs).map(|i| s.add_creature(P1, &format!("Dele {i}"), 3, 3).id()));
    let reins = {
        let mut b = s.add_spell_to_hand_from_oracle(P0, "Reins of Power", true, REINS_OF_POWER);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        });
        b.id()
    };
    let mut runner = s.build();
    for id in &ids {
        runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
    }
    let _ = runner.cast(reins).target_player(P1).commit();
    drive(&mut runner, |_, _| None);
    if next_turn {
        advance_to_next_upkeep(&mut runner);
    }
    ids.iter()
        .map(|id| {
            let obj = &runner.state().objects[id];
            (
                obj.controller,
                !obj.tapped,
                obj.has_keyword(&Keyword::Haste),
            )
        })
        .collect()
}

/// CR 613.1b + CR 608.2e: as duas trocas acontecem juntas — a criatura de P0
/// vai para P1 e as duas de P1 vêm para P0 (nenhuma volta), todas desviradas
/// e com ímpeto.
#[test]
fn reins_of_power_swaps_both_armies_at_once() {
    assert_eq!(
        reins_of_power(1, 2),
        vec![(P1, true, true), (P0, true, true), (P0, true, true)]
    );
}

/// CR 611.2a + CR 514.2: a troca dura até o fim do turno — no turno seguinte
/// cada criatura está de novo com quem a controlava.
#[test]
fn reins_of_power_exchange_ends_with_the_turn() {
    let after = reins_of_power_at(1, 2, true);
    let controllers: Vec<PlayerId> = after.iter().map(|(c, _, _)| *c).collect();
    assert_eq!(controllers, vec![P0, P1, P1]);
    assert!(after.iter().all(|(_, _, haste)| !haste));
}

/// Controle: sem criaturas do oponente, a de P0 só vai para P1 — nada volta.
#[test]
fn reins_of_power_with_empty_opponent_board_hands_over_only() {
    assert_eq!(reins_of_power(1, 0), vec![(P1, true, true)]);
}

// ---------------------------------------------------------------------------
// Twist Allegiance
// ---------------------------------------------------------------------------

const TWIST_ALLEGIANCE: &str = "You and target opponent each gain control of all creatures the other controls until end of turn. Untap those creatures. Those creatures gain haste until end of turn.";

/// P0 conjura Twist Allegiance mirando P1, com `mine` criaturas viradas de P0
/// e `theirs` de P1. Devolve, por criatura (de P0 primeiro), o controlador, se
/// está desvirada e se tem ímpeto.
fn twist_allegiance(mine: usize, theirs: usize) -> Vec<(PlayerId, bool, bool)> {
    twist_allegiance_at(mine, theirs, false)
}

/// Igual a `twist_allegiance`, e com `next_turn` avança até a manutenção do
/// turno seguinte antes de ler o estado.
fn twist_allegiance_at(mine: usize, theirs: usize, next_turn: bool) -> Vec<(PlayerId, bool, bool)> {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let mut ids: Vec<ObjectId> = (0..mine)
        .map(|i| s.add_creature(P0, &format!("Minha {i}"), 2, 2).id())
        .collect();
    ids.extend((0..theirs).map(|i| s.add_creature(P1, &format!("Dele {i}"), 3, 3).id()));
    let twist = {
        let mut b =
            s.add_spell_to_hand_from_oracle(P0, "Twist Allegiance", false, TWIST_ALLEGIANCE);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        });
        b.id()
    };
    let mut runner = s.build();
    for id in &ids {
        runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
    }
    let _ = runner.cast(twist).target_player(P1).commit();
    drive(&mut runner, |_, _| None);
    if next_turn {
        advance_to_next_upkeep(&mut runner);
    }
    ids.iter()
        .map(|id| {
            let obj = &runner.state().objects[id];
            (
                obj.controller,
                !obj.tapped,
                obj.has_keyword(&Keyword::Haste),
            )
        })
        .collect()
}

/// CR 613.1b + CR 608.2c: as duas trocas acontecem juntas e "those creatures"
/// são as criaturas que mudaram de controlador — desviradas e com ímpeto.
#[test]
fn twist_allegiance_swaps_untaps_and_hastes_both_armies() {
    assert_eq!(
        twist_allegiance(2, 1),
        vec![(P1, true, true), (P1, true, true), (P0, true, true)]
    );
}

/// CR 611.2a + CR 514.2: a troca do Twist Allegiance também acaba com o turno.
#[test]
fn twist_allegiance_exchange_ends_with_the_turn() {
    let after = twist_allegiance_at(2, 1, true);
    let controllers: Vec<PlayerId> = after.iter().map(|(c, _, _)| *c).collect();
    assert_eq!(controllers, vec![P0, P0, P1]);
    assert!(after.iter().all(|(_, _, haste)| !haste));
}

/// Controle: sem criaturas de P0, só as de P1 vêm para P0; nada vai para P1.
#[test]
fn twist_allegiance_with_empty_own_board_only_takes() {
    assert_eq!(
        twist_allegiance(0, 2),
        vec![(P0, true, true), (P0, true, true)]
    );
}

// ---------------------------------------------------------------------------
// Sphinx Ambassador
// ---------------------------------------------------------------------------

const SPHINX_AMBASSADOR: &str = "Flying\nWhenever this creature deals combat damage to a player, search that player's library for a card, then that player chooses a card name. If you searched for a creature card that doesn't have that name, you may put it onto the battlefield under your control. Then that player shuffles.";

/// O Sphinx Ambassador de P0 ataca P1 e causa dano. P0 busca na biblioteca de
/// P1 o card `wanted` (entre "Grizzly Bears", criatura, e "Island", terreno),
/// P1 nomeia `named` e P0 aceita colocar o card. Devolve (zona, controlador)
/// do card buscado e quem fez a escolha de nome.
fn sphinx_ambassador(wanted: &str, named: &str) -> (Zone, PlayerId, Option<PlayerId>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    let sphinx = s
        .add_creature_from_oracle(P0, "Sphinx Ambassador", 5, 5, SPHINX_AMBASSADOR)
        .id();
    let bears = s
        .add_creature_to_library_top(P1, "Grizzly Bears", 2, 2)
        .id();
    let island = s.add_land_to_library_top(P1, "Island").id();
    s.with_library_top(P1, &["Forest", "Forest"]);
    let target = if wanted == "Grizzly Bears" {
        bears
    } else {
        island
    };
    let mut runner = s.build();
    runner.state_mut().all_card_names = ["Grizzly Bears", "Island", "Lightning Bolt"]
        .map(String::from)
        .into();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(sphinx, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declara o ataque");
    let mut namer = None;
    for _ in 0..80 {
        let waiting = runner.state().waiting_for.clone();
        if std::env::var("MF_DEBUG").is_ok() {
            println!("WAIT {waiting:?}");
        }
        let action = match &waiting {
            WaitingFor::GameOver { .. } => break,
            WaitingFor::Priority { .. } if runner.state().phase == Phase::End => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            WaitingFor::NamedChoice { player, .. } => {
                namer = Some(*player);
                GameAction::ChooseOption {
                    choice: named.to_string(),
                }
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                if std::env::var("MF_DEBUG").is_ok() {
                    println!("ACTIONS {actions:?}");
                }
                // A busca escolhe o card pedido; a ação opcional é aceita.
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("ObjectId({})", target.0)))
                    .or_else(|| {
                        actions.iter().find(|a| {
                            matches!(a, GameAction::DecideOptionalEffect { accept: true })
                        })
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("uma ação legal")
            }
        };
        runner.act(action).expect("a ação é aceita");
    }
    let obj = &runner.state().objects[&target];
    (obj.zone, obj.controller, namer)
}

/// CR 608.2c + CR 201.2: P1 nomeia outra carta — a criatura buscada entra sob
/// o controle de P0, e quem nomeou foi P1.
#[test]
fn sphinx_ambassador_steals_a_creature_with_another_name() {
    assert_eq!(
        sphinx_ambassador("Grizzly Bears", "Lightning Bolt"),
        (Zone::Battlefield, P0, Some(P1))
    );
}

/// Controle: P1 nomeia exatamente a criatura buscada — ela fica na
/// biblioteca de P1.
#[test]
fn sphinx_ambassador_named_creature_stays_in_library() {
    assert_eq!(
        sphinx_ambassador("Grizzly Bears", "Grizzly Bears"),
        (Zone::Library, P1, Some(P1))
    );
}

/// Controle: um card que não é criatura nunca entra, mesmo com outro nome.
#[test]
fn sphinx_ambassador_noncreature_stays_in_library() {
    assert_eq!(
        sphinx_ambassador("Island", "Lightning Bolt"),
        (Zone::Library, P1, Some(P1))
    );
}

// ---------------------------------------------------------------------------
// Fumble
// ---------------------------------------------------------------------------

const FUMBLE: &str = "Return target creature to its owner's hand. Gain control of all Auras and Equipment that were attached to it, then attach them to another creature.";

struct FumbleBoard {
    victim: ObjectId,
    aura: ObjectId,
    their_sword: ObjectId,
    my_sword: ObjectId,
    hosts: Vec<ObjectId>,
}

/// P1 tem uma criatura com uma Aura e um Equipamento de P1 e um Equipamento de
/// P0. `hosts` são as outras criaturas (de P0 primeiro, depois de P1). P0
/// conjura Fumble nela e, na resolução, escolhe `pick_host` (índice em
/// `hosts`) como a outra criatura.
fn fumble(
    my_hosts: usize,
    their_hosts: usize,
    pick_host: Option<usize>,
) -> (GameRunner, FumbleBoard) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let victim = s.add_creature(P1, "Alvo", 2, 2).id();
    let mut hosts: Vec<ObjectId> = (0..my_hosts)
        .map(|i| s.add_creature(P0, &format!("Minha {i}"), 2, 2).id())
        .collect();
    hosts.extend((0..their_hosts).map(|i| s.add_creature(P1, &format!("Dele {i}"), 3, 3).id()));
    let aura = s
        .add_enchantment_from_oracle(
            P1,
            "Aura Teste",
            "Enchant creature\nEnchanted creature gets +1/+1.",
        )
        .with_subtypes(vec!["Aura"])
        .id();
    let their_sword = s
        .add_artifact_from_oracle(P1, "Espada Dele", "Equipped creature gets +2/+0.")
        .with_subtypes(vec!["Equipment"])
        .id();
    let my_sword = s
        .add_artifact_from_oracle(P0, "Espada Minha", "Equipped creature gets +1/+0.")
        .with_subtypes(vec!["Equipment"])
        .id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Fumble", false, FUMBLE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    for att in [aura, their_sword, my_sword] {
        engine::game::effects::attach::attach_to(runner.state_mut(), att, victim);
    }
    let _ = runner.cast(spell).target_objects(&[victim]).commit();
    let wanted = pick_host.map(|i| hosts[i]);
    drive(&mut runner, |_, actions| {
        let wanted = wanted?;
        actions
            .iter()
            .find(|a| format!("{a:?}").contains(&format!("ObjectId({})", wanted.0)))
            .cloned()
    });
    (
        runner,
        FumbleBoard {
            victim,
            aura,
            their_sword,
            my_sword,
            hosts,
        },
    )
}

fn attached_host(runner: &GameRunner, id: ObjectId) -> Option<ObjectId> {
    runner.state().objects[&id]
        .attached_to
        .and_then(|t| t.as_object())
}

#[test]
fn fumble_moves_every_attachment_to_the_other_creature_under_your_control() {
    let (runner, b) = fumble(1, 0, None);
    let host = b.hosts[0];
    assert_eq!(runner.state().objects[&b.victim].zone, Zone::Hand);
    for att in [b.aura, b.their_sword, b.my_sword] {
        let obj = &runner.state().objects[&att];
        assert_eq!(obj.zone, Zone::Battlefield, "{} continua em jogo", obj.name);
        assert_eq!(obj.controller, P0, "{} passa a ser de P0", obj.name);
        assert_eq!(
            attached_host(&runner, att),
            Some(host),
            "{} vai para a outra criatura",
            obj.name
        );
    }
}

#[test]
fn fumble_attaches_to_the_creature_chosen_on_resolution() {
    let (runner, b) = fumble(1, 1, Some(1));
    let chosen = b.hosts[1];
    for att in [b.aura, b.their_sword, b.my_sword] {
        assert_eq!(attached_host(&runner, att), Some(chosen));
        assert_eq!(runner.state().objects[&att].controller, P0);
    }
    assert_eq!(attached_host(&runner, b.my_sword), Some(chosen));
}

/// Controle: sem outra criatura, nada é anexado; a Aura sem hospedeiro vai
/// para o cemitério (CR 704.5m) e os Equipamentos ficam soltos sob controle
/// de P0 (CR 704.5n).
#[test]
fn fumble_without_another_creature_leaves_equipment_unattached() {
    let (runner, b) = fumble(0, 0, None);
    assert_eq!(runner.state().objects[&b.victim].zone, Zone::Hand);
    assert_eq!(runner.state().objects[&b.aura].zone, Zone::Graveyard);
    for sword in [b.their_sword, b.my_sword] {
        assert_eq!(runner.state().objects[&sword].zone, Zone::Battlefield);
        assert_eq!(runner.state().objects[&sword].controller, P0);
        assert_eq!(attached_host(&runner, sword), None);
    }
}

// ---------------------------------------------------------------------------
// Deliver Unto Evil
// ---------------------------------------------------------------------------

const DELIVER_UNTO_EVIL: &str = "Choose up to four target cards in your graveyard. If you control a Bolas planeswalker, return those cards to your hand. Otherwise, an opponent chooses two of them. Leave the chosen cards in your graveyard and put the rest into your hand.\nExile Deliver Unto Evil.";

/// P0 conjura Deliver Unto Evil mirando `targets` cartas do próprio cemitério
/// (há sempre uma carta a mais, fora dos alvos). Com `bolas`, P0 controla um
/// planeswalker Bolas. P1 escolhe as duas primeiras cartas-alvo. Devolve a
/// zona de cada carta do cemitério (alvos primeiro, a extra por último) e a
/// zona da própria mágica.
fn deliver_unto_evil(targets: usize, bolas: bool) -> (Vec<Zone>, Zone) {
    deliver_with(DELIVER_UNTO_EVIL, targets, bolas)
}

fn deliver_with(oracle: &str, targets: usize, bolas: bool) -> (Vec<Zone>, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let cards: Vec<ObjectId> = (0..=targets)
        .map(|i| {
            s.add_creature_to_graveyard(P0, &format!("Carta {i}"), 2, 2)
                .id()
        })
        .collect();
    if bolas {
        s.add_planeswalker_from_oracle(P0, "Bolas Teste", "Bolas", 5, "+1: You gain 1 life.");
    }
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Deliver Unto Evil", false, oracle)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    let _ = runner
        .cast(spell)
        .target_objects(&cards[..targets])
        .commit();
    let chosen: Vec<ObjectId> = cards.iter().take(2).copied().collect();
    drive(&mut runner, |_, actions| {
        actions
            .iter()
            .find(|a| matches!(a, GameAction::SelectCards { cards } if *cards == chosen))
            .cloned()
    });
    let zones = cards
        .iter()
        .map(|id| runner.state().objects[id].zone)
        .collect();
    (zones, runner.state().objects[&spell].zone)
}

#[test]
fn deliver_unto_evil_opponent_keeps_two_in_the_graveyard() {
    let (zones, spell) = deliver_unto_evil(4, false);
    assert_eq!(
        zones,
        vec![
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Hand,
            Zone::Hand,
            Zone::Graveyard
        ]
    );
    assert_eq!(spell, Zone::Exile);
}

#[test]
fn deliver_unto_evil_with_bolas_returns_every_target() {
    let (zones, spell) = deliver_unto_evil(4, true);
    assert_eq!(
        zones,
        vec![
            Zone::Hand,
            Zone::Hand,
            Zone::Hand,
            Zone::Hand,
            Zone::Graveyard
        ]
    );
    assert_eq!(spell, Zone::Exile);
}

/// Controle: com três alvos e sem Bolas, só o que o oponente não escolheu vai
/// para a mão; a carta que não foi alvo fica no cemitério.
#[test]
fn deliver_unto_evil_with_three_targets_returns_one() {
    let (zones, _) = deliver_unto_evil(3, false);
    assert_eq!(
        zones,
        vec![
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Hand,
            Zone::Graveyard
        ]
    );
}
