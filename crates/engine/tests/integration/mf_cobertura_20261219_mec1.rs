//! Cobertura do motor, bloco mec1 (sessão manual de 19/12/2026): cartas que pediam
//! peça nova no motor. Cada correção tem um teste que joga a carta e um caso de
//! controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{
    CastPaymentMode, CastingVariant, StackEntry, StackEntryKind, WaitingFor,
};
use engine::types::identifiers::{CardId, ObjectId};
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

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

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// Uma mágica do oponente na pilha (o molde de `counter_rider_tail_8762.rs`).
fn opponent_spell_on_stack(runner: &mut GameRunner, controller: PlayerId) -> ObjectId {
    let spell = engine::game::zones::create_object(
        runner.state_mut(),
        CardId(701),
        controller,
        "Shock".to_string(),
        Zone::Stack,
    );
    if let Some(obj) = runner.state_mut().objects.get_mut(&spell) {
        obj.card_types.core_types = vec![CoreType::Instant];
    }
    runner.state_mut().stack.push_back(StackEntry {
        id: spell,
        source_id: spell,
        controller,
        kind: StackEntryKind::Spell {
            card_id: CardId(701),
            ability: None,
            casting_variant: CastingVariant::Normal,
            actual_mana_spent: 0,
        },
    });
    spell
}

/// Responde os prompts escolhendo a primeira ação legal, ou a seleção de alvos
/// `pick` quando ela é oferecida; passa a prioridade até a pilha esvaziar.
fn drive(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameRunner, &[GameAction]) -> Option<GameAction>,
) {
    for _ in 0..40 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::GameOver { .. }) {
            break;
        }
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner
                .act(GameAction::PassPriority)
                .expect("passa a prioridade");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        if std::env::var("MF_DEBUG").is_ok() {
            println!(
                "WAIT {:?}\nACTIONS {:?}",
                std::mem::discriminant(&waiting),
                actions
            );
        }
        let action = pick(runner, &actions).or_else(|| actions.first().cloned());
        let Some(action) = action else { break };
        runner.act(action).expect("responde o prompt");
    }
}

// ---------------------------------------------------------------------------
// Devious Cover-Up
// ---------------------------------------------------------------------------

const DEVIOUS_COVER_UP: &str = "Counter target spell. If that spell is countered this way, exile it instead of putting it into its owner's graveyard. You may shuffle up to four target cards from your graveyard into your library.";

/// Conjura a Devious Cover-Up contra uma mágica do oponente e escolhe como
/// alvos do "shuffle" os cards `chosen` do cemitério. Devolve as zonas da
/// mágica anulada, dos cards escolhidos e de um card do cemitério não escolhido.
fn devious_cover_up(choose_graveyard: bool) -> (Zone, Vec<Zone>, Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let mut cs = s.add_spell_to_hand_from_oracle(P0, "Devious Cover-Up", true, DEVIOUS_COVER_UP);
    cs.with_mana_cost(free());
    let counter = cs.id();
    let chosen: Vec<ObjectId> = (0..2)
        .map(|_| s.add_spell_to_graveyard(P0, "Lightning Bolt", true).id())
        .collect();
    let left = s.add_spell_to_graveyard(P0, "Shock", true).id();
    let mut runner = s.build();
    let spell = opponent_spell_on_stack(&mut runner, P1);
    let library_before = runner.state().players[0].library.len();
    cast(&mut runner, counter).expect("conjura a Devious Cover-Up");
    let mut picked: Vec<ObjectId> = Vec::new();
    drive(&mut runner, |_, actions| {
        let choose = |id: ObjectId| {
            actions.iter().find(|a| {
                matches!(a, GameAction::ChooseTarget { target: Some(engine::types::ability::TargetRef::Object(o)) } if *o == id)
            })
        };
        if let Some(a) = choose(spell) {
            return Some(a.clone());
        }
        if choose_graveyard {
            for id in &chosen {
                if !picked.contains(id) {
                    if let Some(a) = choose(*id) {
                        picked.push(*id);
                        return Some(a.clone());
                    }
                }
            }
        }
        actions
            .iter()
            .find(|a| {
                matches!(
                    a,
                    GameAction::ChooseTarget { target: None }
                        | GameAction::DecideOptionalEffect { accept: true }
                )
            })
            .cloned()
    });
    let zones = chosen.iter().map(|id| zone(&runner, *id)).collect();
    let library_after = runner.state().players[0].library.len();
    (
        zone(&runner, spell),
        zones,
        zone(&runner, left),
        library_after - library_before,
    )
}

/// CR 608.2c + CR 601.2c: a Devious Cover-Up anula e exila a mágica, e os dois
/// cards escolhidos como alvo voltam ao grimório; o não escolhido fica.
#[test]
fn devious_cover_up_shuffles_its_graveyard_targets_into_the_library() {
    let (spell, chosen, left, added) = devious_cover_up(true);
    assert_eq!(spell, Zone::Exile, "a mágica anulada vai para o exílio");
    assert_eq!(chosen, vec![Zone::Library, Zone::Library]);
    assert_eq!(
        left,
        Zone::Graveyard,
        "o card não escolhido fica no cemitério"
    );
    assert_eq!(added, 2);
}

/// Controle: sem alvos no cemitério ("up to four"), só a anulação acontece.
#[test]
fn devious_cover_up_without_graveyard_targets_only_counters() {
    let (spell, chosen, left, added) = devious_cover_up(false);
    assert_eq!(spell, Zone::Exile);
    assert_eq!(chosen, vec![Zone::Graveyard, Zone::Graveyard]);
    assert_eq!(left, Zone::Graveyard);
    assert_eq!(added, 0);
}

// ---------------------------------------------------------------------------
// Divine Intervention
// ---------------------------------------------------------------------------

const DIVINE_INTERVENTION: &str = "This enchantment enters with two intervention counters on it.\nAt the beginning of your upkeep, remove an intervention counter from this enchantment.\nWhen you remove the last intervention counter from this enchantment, the game is a draw.";

/// Fim do turno de P0; a Divine Intervention de P1 tem `counters` marcadores.
/// Passa até a manutenção de P1 e resolve os gatilhos. Devolve o estado de
/// espera e os marcadores que sobraram.
fn divine_intervention(counters: u32) -> (WaitingFor, u32) {
    use engine::types::counter::CounterType;
    let kind = CounterType::Generic("intervention".to_string());
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let divine = s
        .add_enchantment_from_oracle(P1, "Divine Intervention", DIVINE_INTERVENTION)
        .id();
    s.with_counter(divine, kind.clone(), counters);
    let mut runner = s.build();
    runner.advance_to_upkeep();
    drive(&mut runner, |_, _| None);
    let left = runner.state().objects[&divine]
        .counters
        .get(&kind)
        .copied()
        .unwrap_or(0);
    (runner.state().waiting_for.clone(), left)
}

/// CR 104.4c + CR 122.1: tirar o último marcador empata o jogo.
#[test]
fn divine_intervention_last_counter_draws_the_game() {
    let (waiting, left) = divine_intervention(1);
    assert_eq!(left, 0);
    assert!(
        matches!(waiting, WaitingFor::GameOver { winner: None }),
        "o jogo termina empatado, sem vencedor: {waiting:?}"
    );
}

/// Controle: com dois marcadores, tirar um não empata.
#[test]
fn divine_intervention_with_a_counter_left_continues() {
    let (waiting, left) = divine_intervention(2);
    assert_eq!(left, 1);
    assert!(
        !matches!(waiting, WaitingFor::GameOver { .. }),
        "o jogo continua: {waiting:?}"
    );
}

// ---------------------------------------------------------------------------
// Urabrask, Heretic Praetor
// ---------------------------------------------------------------------------

const URABRASK: &str = "Haste\nAt the beginning of your upkeep, exile the top card of your library. You may play it this turn.\nAt the beginning of each opponent's upkeep, the next time they would draw a card this turn, instead they exile the top card of their library. They may play it this turn.";

/// Fim do turno de P0, que controla o Urabrask (ou não, no controle). Passa
/// pela manutenção de P1 até a fase principal dele. Devolve a zona do card do
/// topo de P1 e se P1 pode jogá-lo do exílio.
fn urabrask(with_urabrask: bool) -> (Zone, bool, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["Island", "Island", "Island"]);
    s.with_library_top(P1, &["Mountain", "Forest", "Forest"]);
    if with_urabrask {
        s.add_creature_from_oracle(P0, "Urabrask, Heretic Praetor", 4, 4, URABRASK);
    }
    let mut runner = s.build();
    let top = *runner.state().players[1]
        .library
        .front()
        .expect("P1 tem biblioteca");
    let hand_before = runner.state().players[1].hand.len();
    runner.advance_to_upkeep();
    drive(&mut runner, |_, _| None);
    runner.advance_to_phase(Phase::PreCombatMain);
    drive(&mut runner, |_, _| None);
    let obj = &runner.state().objects[&top];
    let playable = obj
        .casting_permissions
        .iter()
        .any(|p| matches!(p, engine::types::ability::CastingPermission::PlayFromExile { granted_to, .. } if *granted_to == P1));
    let drawn = runner.state().players[1].hand.len() - hand_before;
    (obj.zone, playable, drawn)
}

/// CR 614.6 + CR 611.2a: a compra de P1 vira o exílio do card do topo, e P1
/// pode jogá-lo neste turno.
#[test]
fn urabrask_turns_the_opponents_draw_into_an_exile_they_may_play() {
    let (top_zone, playable, drawn) = urabrask(true);
    assert_eq!(top_zone, Zone::Exile, "o card do topo de P1 foi exilado");
    assert!(playable, "P1 (dono do card) pode jogá-lo do exílio");
    assert_eq!(drawn, 0, "a compra foi substituída");
}

/// Controle: sem o Urabrask, P1 compra normalmente.
#[test]
fn urabrask_absent_the_opponent_draws_normally() {
    let (top_zone, playable, drawn) = urabrask(false);
    assert_eq!(top_zone, Zone::Hand);
    assert!(!playable);
    assert_eq!(drawn, 1);
}

// ---------------------------------------------------------------------------
// Soul Partition
// ---------------------------------------------------------------------------

const SOUL_PARTITION: &str = "Exile target nonland permanent. For as long as that card remains exiled, its owner may play it. A spell cast by an opponent this way costs {2} more to cast.";

/// P0 conjura Soul Partition num permanente com lampejo de `owner` (custo {1}).
/// Depois o dono tenta conjurá-lo do exílio com `mana` manas incolores.
/// Devolve se o card ficou no exílio, se a conjuração entrou na pilha e o
/// modificador de custo guardado na permissão.
fn soul_partition(owner: PlayerId, mana: usize) -> (bool, bool, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let partition = s
        .add_spell_to_hand_from_oracle(P0, "Soul Partition", true, SOUL_PARTITION)
        .with_mana_cost(free())
        .id();
    let flier = {
        let mut b = s.add_creature(owner, "Corvo Veloz", 1, 1);
        b.with_keyword(Keyword::Flash);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 1,
        });
        b.id()
    };
    let mut runner = s.build();
    cast(&mut runner, partition).expect("conjura Soul Partition");
    let chosen = engine::types::ability::TargetRef::Object(flier);
    drive(&mut runner, |_, actions| {
        actions
            .iter()
            .find(|a| match a {
                GameAction::ChooseTarget { target: Some(t) } => *t == chosen,
                GameAction::SelectTargets { targets } => targets == &vec![chosen.clone()],
                _ => false,
            })
            .cloned()
    });
    let exiled = zone(&runner, flier) == Zone::Exile;
    let surcharge = runner.state().objects[&flier]
        .casting_permissions
        .iter()
        .any(|p| {
            matches!(
                p,
                engine::types::ability::CastingPermission::PlayFromExile {
                    cast_cost_modifier: Some(_),
                    ..
                }
            )
        });
    // O dono recebe a prioridade e tenta conjurar o card do exílio.
    if owner == P1 {
        runner.act(GameAction::PassPriority).expect("P0 passa");
    }
    give_mana(&mut runner, owner, &vec![ManaType::Colorless; mana]);
    let cast_ok = cast(&mut runner, flier).is_ok() && {
        drive(&mut runner, |_, _| None);
        zone(&runner, flier) == Zone::Battlefield
    };
    (exiled && cast_ok, surcharge, exiled)
}

/// CR 601.2f: o oponente dono do card paga {1} + {2} para conjurá-lo.
#[test]
fn soul_partition_opponent_pays_two_more_to_cast_the_exiled_card() {
    let (cast_with_three, surcharge, exiled) = soul_partition(P1, 3);
    assert!(exiled, "o permanente foi exilado");
    assert!(surcharge, "a permissão de P1 carrega o aumento de custo");
    assert!(cast_with_three, "com {{3}} P1 conjura o card do exílio");
    let (cast_with_one, _, _) = soul_partition(P1, 1);
    assert!(
        !cast_with_one,
        "com {{1}} P1 não consegue: custa {{2}} a mais"
    );
}

/// Controle: o próprio conjurador, dono do card, joga-o sem aumento.
#[test]
fn soul_partition_owner_who_is_not_an_opponent_pays_no_surcharge() {
    let (cast_with_one, surcharge, exiled) = soul_partition(P0, 1);
    assert!(exiled);
    assert!(!surcharge, "sem aumento para quem não é oponente");
    assert!(cast_with_one, "com {{1}} P0 conjura o card do exílio");
}

// ---------------------------------------------------------------------------
// Jade Orb of Dragonkind
// ---------------------------------------------------------------------------

const JADE_ORB: &str = "{T}: Add {G}. When you spend this mana to cast a Dragon creature spell, it enters with an additional +1/+1 counter on it and gains hexproof until your next turn. (It can't be the target of spells or abilities your opponents control.)";

/// P0 só tem a Jade Orb como fonte de mana e conjura uma criatura de custo {G}
/// (Dragão ou não). Devolve os marcadores +1/+1 e se ela tem resistência a
/// magia no campo, e de novo depois do turno do oponente começar.
fn jade_orb(dragon: bool) -> (u32, bool, bool) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest", "Forest"]);
    s.add_artifact_from_oracle(P0, "Jade Orb of Dragonkind", JADE_ORB);
    let creature = {
        let mut b = s.add_creature_to_hand(P0, "Filhote", 2, 2);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 0,
        });
        if dragon {
            b.with_subtypes(vec!["Dragon"]);
        }
        b.id()
    };
    let mut runner = s.build();
    cast(&mut runner, creature).expect("conjura a criatura com a mana da Orb");
    drive(&mut runner, |_, _| None);
    assert_eq!(zone(&runner, creature), Zone::Battlefield);
    let obj = &runner.state().objects[&creature];
    let counters = obj
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    let hexproof = obj.has_keyword(&Keyword::Hexproof);
    // CR 611.2a: "until your next turn" atravessa o turno do oponente.
    runner.advance_to_end_step();
    runner.advance_to_upkeep();
    let still = runner.state().objects[&creature].has_keyword(&Keyword::Hexproof);
    (counters, hexproof, still)
}

/// CR 106.6a + CR 614.1c: o Dragão pago com a mana da Orb entra com um
/// marcador +1/+1 a mais e tem resistência a magia até o próximo turno de P0.
#[test]
fn jade_orb_dragon_enters_with_a_counter_and_hexproof() {
    let (counters, hexproof, still) = jade_orb(true);
    assert_eq!(counters, 1);
    assert!(hexproof, "o Dragão ganha resistência a magia");
    assert!(still, "a resistência dura durante o turno do oponente");
}

/// Controle: uma criatura que não é Dragão não ganha nada.
#[test]
fn jade_orb_non_dragon_gets_nothing() {
    let (counters, hexproof, _) = jade_orb(false);
    assert_eq!(counters, 0);
    assert!(!hexproof);
}

// ---------------------------------------------------------------------------
// Spelltwine
// ---------------------------------------------------------------------------

const SPELLTWINE: &str = "Exile target instant or sorcery card from your graveyard and target instant or sorcery card from an opponent's graveyard. Copy those cards. Cast the copies if able without paying their mana costs. Exile Spelltwine.";

/// P0 conjura Spelltwine com um feitiço "ganhe 3 vidas" no próprio cemitério e
/// uma mágica instantânea "compre dois cards" no cemitério de P1. `decline`
/// tenta recusar a conjuração das cópias. Devolve (vida ganha, cards comprados,
/// zonas dos dois cards e da Spelltwine).
fn spelltwine(decline: bool) -> (i32, usize, Zone, Zone, Zone) {
    spelltwine_with(SPELLTWINE, decline)
}

fn spelltwine_with(oracle: &str, decline: bool) -> (i32, usize, Zone, Zone, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island", "Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let twine = s
        .add_spell_to_hand_from_oracle(P0, "Spelltwine", false, oracle)
        .with_mana_cost(free())
        .id();
    let mine = {
        let mut b = s.add_spell_to_graveyard(P0, "Bênção", false);
        b.from_oracle_text("You gain 3 life.");
        b.id()
    };
    let theirs = {
        let mut b = s.add_spell_to_graveyard(P1, "Estudo", true);
        b.from_oracle_text("Draw two cards.");
        b.id()
    };
    let mut runner = s.build();
    let life = runner.state().players[0].life;
    let hand = runner.state().players[0].hand.len();
    cast(&mut runner, twine).expect("conjura Spelltwine");
    let (a, b) = (
        engine::types::ability::TargetRef::Object(mine),
        engine::types::ability::TargetRef::Object(theirs),
    );
    drive(&mut runner, |_, actions| {
        let pick = actions.iter().find(|act| match act {
            GameAction::ChooseTarget { target: Some(t) } => *t == a || *t == b,
            GameAction::SelectTargets { targets } => targets.contains(&a) || targets.contains(&b),
            _ => false,
        });
        if pick.is_some() {
            return pick.cloned();
        }
        // Cópias a conjurar: todas, ou nenhuma se `decline`.
        actions
            .iter()
            .filter_map(|act| match act {
                GameAction::SelectCards { cards } => Some((cards.len(), act)),
                _ => None,
            })
            .max_by_key(|(n, _)| if decline { usize::MAX - n } else { *n })
            .map(|(_, act)| act.clone())
    });
    (
        runner.state().players[0].life - life,
        runner.state().players[0].hand.len() + 1 - hand,
        zone(&runner, mine),
        zone(&runner, theirs),
        zone(&runner, twine),
    )
}

/// CR 707.12: as duas cópias são conjuradas e resolvem; os originais ficam no
/// exílio e a Spelltwine também.
#[test]
fn spelltwine_casts_both_copies() {
    let (gained, drawn, mine, theirs, twine) = spelltwine(false);
    assert_eq!(gained, 3, "a cópia de \"ganhe 3 vidas\" resolveu");
    assert_eq!(
        drawn, 2,
        "a cópia de \"compre dois cards\" resolveu para P0"
    );
    assert_eq!(
        (mine, theirs, twine),
        (Zone::Exile, Zone::Exile, Zone::Exile)
    );
}

/// CR 707.12: "if able" — conjurar as cópias é obrigatório; recusar não é opção.
#[test]
fn spelltwine_copies_are_cast_even_when_declining() {
    let (gained, drawn, _, _, _) = spelltwine(true);
    assert_eq!((gained, drawn), (3, 2));
}

/// Controle (CR 707.12a): com "you may cast the copies" a escolha continua
/// livre — recusar não conjura nenhuma cópia.
#[test]
fn copies_may_be_declined_without_if_able() {
    let may = SPELLTWINE.replace("Cast the copies if able", "You may cast the copies");
    let (gained, drawn, _, _, _) = spelltwine_with(&may, true);
    assert_eq!((gained, drawn), (0, 0));
}

// ---------------------------------------------------------------------------
// Muse Vortex
// ---------------------------------------------------------------------------

const MUSE_VORTEX: &str = "Exile the top X cards of your library. You may cast an instant or sorcery spell with mana value X or less from among them without paying its mana cost. Then put the exiled instant and sorcery cards that weren't cast this way into your hand and the rest on the bottom of your library in a random order.";

/// P0 conjura Muse Vortex com X=3 sobre uma instantânea de valor 1 ("ganhe 2
/// vidas"), um feitiço de valor 5 e uma criatura. `cast_one` conjura a
/// instantânea do exílio. Devolve (vida ganha, zonas da instantânea, do
/// feitiço e da criatura, posição da criatura contada do fundo do grimório).
fn muse_vortex(cast_one: bool) -> (i32, Zone, Zone, Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island", "Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let bear = s.add_creature_to_library_top(P0, "Urso", 2, 2).id();
    let big = {
        let mut b = s.add_spell_to_library_top(P0, "Grande", false);
        b.from_oracle_text("Draw a card.");
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 5,
        });
        b.id()
    };
    let small = {
        let mut b = s.add_spell_to_library_top(P0, "Bênção", true);
        b.from_oracle_text("You gain 2 life.");
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 1,
        });
        b.id()
    };
    let vortex = s
        .add_spell_to_hand_from_oracle(P0, "Muse Vortex", false, MUSE_VORTEX)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, P0, &[ManaType::Blue; 5]);
    let life = runner.state().players[0].life;
    cast(&mut runner, vortex).expect("conjura Muse Vortex");
    drive(&mut runner, |_, actions| {
        if let Some(x) = actions
            .iter()
            .find(|a| matches!(a, GameAction::ChooseX { value: 3 }))
        {
            return Some(x.clone());
        }
        let wants_small = |a: &GameAction| match a {
            GameAction::CastSpell { object_id, .. } => *object_id == small,
            GameAction::FreeCastWindowChoice { selection } => *selection == Some(small),
            _ => false,
        };
        let declines = |a: &GameAction| match a {
            GameAction::FreeCastWindowChoice { selection } => selection.is_none(),
            GameAction::PassPriority => true,
            _ => false,
        };
        actions
            .iter()
            .find(|a| {
                if cast_one {
                    wants_small(a)
                } else {
                    declines(a)
                }
            })
            .cloned()
    });
    let library = &runner.state().players[0].library;
    let from_bottom = library
        .iter()
        .rev()
        .position(|id| *id == bear)
        .unwrap_or(usize::MAX);
    (
        runner.state().players[0].life - life,
        zone(&runner, small),
        zone(&runner, big),
        zone(&runner, bear),
        from_bottom,
    )
}

/// CR 608.2c + CR 401.4: a instantânea conjurada resolve; o feitiço caro, que
/// não foi conjurado, vai para a mão; a criatura vai para o fundo do grimório.
#[test]
fn muse_vortex_puts_uncast_spells_in_hand_and_the_rest_on_the_bottom() {
    let (gained, small, big, bear, from_bottom) = muse_vortex(true);
    assert_eq!(gained, 2, "a instantânea foi conjurada do exílio");
    assert_eq!(small, Zone::Graveyard);
    assert_eq!(big, Zone::Hand, "o feitiço não conjurado vai para a mão");
    assert_eq!(
        (bear, from_bottom),
        (Zone::Library, 0),
        "a criatura no fundo"
    );
}

/// Controle: sem conjurar nada, as duas mágicas vão para a mão e a criatura
/// para o fundo.
#[test]
fn muse_vortex_without_casting_returns_both_spells_to_hand() {
    let (gained, small, big, bear, from_bottom) = muse_vortex(false);
    assert_eq!(gained, 0);
    assert_eq!((small, big), (Zone::Hand, Zone::Hand));
    assert_eq!((bear, from_bottom), (Zone::Library, 0));
}

// ---------------------------------------------------------------------------
// Rogues' Gallery
// ---------------------------------------------------------------------------

const ROGUES_GALLERY: &str =
    "For each color, return up to one target creature card of that color from your graveyard to your hand.";

/// P0 conjura Rogues' Gallery com dois Goblins vermelhos, um Urso verde e um
/// Golem incolor no cemitério e tenta anunciar `pick` como alvos (pelos índices
/// 0 = Goblin, 1 = Outro Goblin, 2 = Urso, 3 = Golem). Devolve se os alvos
/// foram aceitos e as zonas dos quatro cards ao fim.
fn rogues_gallery(pick: &[usize]) -> (bool, Vec<Zone>) {
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let gallery = s
        .add_spell_to_hand_from_oracle(P0, "Rogues' Gallery", false, ROGUES_GALLERY)
        .with_mana_cost(free())
        .id();
    let mut cards = Vec::new();
    for (name, color) in [
        ("Goblin", Some(ManaColor::Red)),
        ("Outro Goblin", Some(ManaColor::Red)),
        ("Urso", Some(ManaColor::Green)),
        ("Golem", None),
    ] {
        let mut b = s.add_creature_to_graveyard(P0, name, 2, 2);
        b.with_color(color.into_iter().collect());
        cards.push(b.id());
    }
    let mut runner = s.build();
    cast(&mut runner, gallery).expect("conjura Rogues' Gallery");
    let chosen: Vec<TargetRef> = pick.iter().map(|&i| TargetRef::Object(cards[i])).collect();
    let accepted = runner
        .act(GameAction::SelectTargets { targets: chosen })
        .is_ok();
    if accepted {
        drive(&mut runner, |_, _| None);
    }
    (
        accepted,
        cards.iter().map(|&id| zone(&runner, id)).collect(),
    )
}

/// CR 115.1 + CR 105.1: um alvo vermelho e um verde voltam para a mão; os
/// outros ficam no cemitério.
#[test]
fn rogues_gallery_returns_one_creature_per_color() {
    let (accepted, zones) = rogues_gallery(&[0, 2]);
    assert!(
        accepted,
        "um Goblin vermelho e um Urso verde são alvos legais"
    );
    assert_eq!(
        zones,
        vec![Zone::Hand, Zone::Graveyard, Zone::Hand, Zone::Graveyard]
    );
}

/// Controle: dois alvos da mesma cor única, ou um card incolor, não podem ser
/// anunciados.
#[test]
fn rogues_gallery_refuses_two_targets_of_one_color_or_a_colorless_one() {
    let (two_reds, _) = rogues_gallery(&[0, 1]);
    assert!(
        !two_reds,
        "dois Goblins só vermelhos não ocupam cores distintas"
    );
    let (colorless, _) = rogues_gallery(&[3]);
    assert!(!colorless, "um card incolor não tem cor para ocupar");
}
