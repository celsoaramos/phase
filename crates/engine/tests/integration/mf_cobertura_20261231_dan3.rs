//! Cobertura de cartas, 31/12/2026: cópias, estáticas, condições e escolhas.

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{ChosenAttribute, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::{CoreType, Supertype};
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::{Keyword, KeywordKind, ProtectionTarget};
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn mana(color: ManaType, amount: usize) -> Vec<ManaUnit> {
    (0..amount)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
}

fn counters(runner: &GameRunner, id: ObjectId, counter: CounterType) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&counter)
        .copied()
        .unwrap_or(0)
}

/// Passa a vez, sem atacar, até `done`; decisões automáticas usam a primeira resposta legal.
fn pass_until(runner: &mut GameRunner, done: impl Fn(&GameState) -> bool) {
    for _ in 0..400 {
        let state = runner.state();
        if done(state) {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("an answer"),
        };
        runner.act(action).expect("legal");
    }
    panic!("never got there: {:?}", runner.state().waiting_for);
}

// ---------------------------------------------------------------------------
// Cópias
// ---------------------------------------------------------------------------

const ALTERED_EGO: &str = "This spell can't be countered.\nYou may have this creature enter as a copy of any creature on the battlefield, except it enters with X additional +1/+1 counters on it.";

fn altered_ego(x: u32, copy: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
    // Sem copiar, ela é 0/0 e morreria: o efeito a mantém viva para a contagem.
    scenario.add_enchantment_from_oracle(P0, "Glory", "Creatures you control get +1/+1.");
    let ego = scenario
        .add_creature_to_hand_from_oracle(P0, "Altered Ego", 0, 0, ALTERED_EGO)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::X, ManaCostShard::Green, ManaCostShard::Blue],
        })
        .id();
    let mut pool = mana(ManaType::Green, 6);
    pool.extend(mana(ManaType::Blue, 4));
    scenario.with_mana_pool(P0, pool);
    let mut runner = scenario.build();
    let cast = runner.cast(ego).x(x);
    if copy {
        cast.replacement_choice(0).copy_target(bear).resolve();
    } else {
        cast.replacement_choice(1).resolve();
    }
    (runner, ego)
}

/// CR 707.9 + CR 107.3m: a cópia entra com X marcadores, o X pago na mágica.
#[test]
fn altered_ego_enters_with_x_counters_as_the_copy() {
    let (runner, ego) = altered_ego(3, true);
    let object = &runner.state().objects[&ego];
    assert_eq!(object.name, "Quiet Bear");
    assert_eq!(counters(&runner, ego, CounterType::Plus1Plus1), 3);
    assert_eq!((object.power, object.toughness), (Some(6), Some(6)));
}

#[test]
fn altered_ego_with_x_zero_has_no_counter() {
    let (runner, ego) = altered_ego(0, true);
    assert_eq!(runner.state().objects[&ego].name, "Quiet Bear");
    assert_eq!(counters(&runner, ego, CounterType::Plus1Plus1), 0);
}

/// Quem não copia não aplica a exceção da cópia.
#[test]
fn altered_ego_declined_has_no_counter() {
    let (runner, ego) = altered_ego(3, false);
    let object = &runner.state().objects[&ego];
    assert_eq!(object.zone, Zone::Battlefield);
    assert_eq!(object.name, "Altered Ego");
    assert_eq!(counters(&runner, ego, CounterType::Plus1Plus1), 0);
}

const MORITTE: &str = "Changeling (This card is every creature type.)\nYou may have Moritte enter as a copy of a permanent you control, except it's legendary and snow in addition to its other types and, if it's a creature, it enters with two additional +1/+1 counters on it and has changeling.";

fn moritte(copy_creature: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario
        .add_creature(P0, "Quiet Bear", 2, 2)
        .with_subtypes(vec!["Bear"])
        .id();
    let rock = scenario
        .add_artifact_from_oracle(P0, "Quiet Rock", "{T}: Add {C}.")
        .id();
    let moritte = scenario
        .add_creature_to_hand(P0, "Moritte of the Frost", 0, 0)
        .from_oracle_text_with_keywords(&["Changeling"], MORITTE)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(moritte)
        .replacement_choice(0)
        .copy_target(if copy_creature { bear } else { rock })
        .resolve();
    (runner, moritte)
}

/// CR 707.9f: a condição "se for uma criatura" vale para os marcadores e para o changeling;
/// lendária e da neve valem sempre.
#[test]
fn moritte_copying_a_creature_gets_counters_and_changeling() {
    let (runner, moritte) = moritte(true);
    let object = &runner.state().objects[&moritte];
    assert_eq!(object.name, "Quiet Bear");
    for supertype in [Supertype::Legendary, Supertype::Snow] {
        assert!(object.card_types.supertypes.contains(&supertype));
    }
    assert_eq!(counters(&runner, moritte, CounterType::Plus1Plus1), 2);
    assert!(object.has_keyword(&Keyword::Changeling));
    assert_eq!((object.power, object.toughness), (Some(4), Some(4)));
}

#[test]
fn moritte_copying_a_noncreature_gets_neither() {
    let (runner, moritte) = moritte(false);
    let object = &runner.state().objects[&moritte];
    assert_eq!(object.name, "Quiet Rock");
    assert_eq!(object.card_types.core_types, vec![CoreType::Artifact]);
    for supertype in [Supertype::Legendary, Supertype::Snow] {
        assert!(object.card_types.supertypes.contains(&supertype));
    }
    assert_eq!(counters(&runner, moritte, CounterType::Plus1Plus1), 0);
    assert!(!object.has_keyword(&Keyword::Changeling));
}

const VIZIER: &str = "You may have this creature enter as a copy of any creature on the battlefield, except if this creature was embalmed, the token has no mana cost, it's white, and it's a Zombie in addition to its other types.\nEmbalm {3}{U}{U}";

/// CR 702.128a: conjurada da mão ela não foi embalsamada, e a cópia fica igual ao original.
/// (A ficha embalsamada está em `vizier_of_many_faces_embalm_copy_panic_5278`.)
#[test]
fn vizier_cast_from_hand_is_a_plain_copy() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let cost = ManaCost::Cost {
        generic: 1,
        shards: vec![ManaCostShard::Green],
    };
    let bear = scenario
        .add_creature(P1, "Quiet Bear", 2, 2)
        .with_subtypes(vec!["Bear"])
        .with_color(vec![ManaColor::Green])
        .with_mana_cost(cost.clone())
        .id();
    let vizier = scenario
        .add_creature_to_hand(P0, "Vizier of Many Faces", 0, 0)
        .from_oracle_text_with_keywords(&["Embalm"], VIZIER)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(vizier)
        .replacement_choice(0)
        .copy_target(bear)
        .resolve();
    let object = &runner.state().objects[&vizier];
    assert_eq!(object.name, "Quiet Bear");
    assert_eq!(object.card_types.subtypes, vec!["Bear".to_string()]);
    assert_eq!(object.color, vec![ManaColor::Green]);
    assert_eq!(object.mana_cost, cost);
}

const FLESH_DUPLICATE: &str = "You may have this creature enter as a copy of any creature on the battlefield, except it has vanishing 3 if that creature doesn't have vanishing.";

fn flesh_duplicate(vanishing: Option<u32>) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = match vanishing {
        Some(n) => scenario
            .add_creature(P1, "Fading Bear", 2, 2)
            .from_oracle_text_with_keywords(&["Vanishing"], &format!("Vanishing {n}"))
            .id(),
        None => scenario.add_creature(P1, "Quiet Bear", 2, 2).id(),
    };
    let duplicate = scenario
        .add_creature_to_hand_from_oracle(P0, "Flesh Duplicate", 0, 0, FLESH_DUPLICATE)
        .id();
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    let mut runner = scenario.build();
    runner
        .cast(duplicate)
        .replacement_choice(0)
        .copy_target(bear)
        .resolve();
    (runner, duplicate)
}

fn vanishing_values(runner: &GameRunner, id: ObjectId) -> Vec<u32> {
    runner.state().objects[&id]
        .keywords
        .iter()
        .filter(|k| k.kind() == KeywordKind::Vanishing)
        .map(|k| match k {
            Keyword::Vanishing(n) => *n,
            other => panic!("{other:?}"),
        })
        .collect()
}

/// CR 702.63a: a cópia entra com três marcadores de tempo e perde um na sua manutenção.
#[test]
fn flesh_duplicate_enters_with_three_time_counters() {
    let (mut runner, duplicate) = flesh_duplicate(None);
    assert_eq!(runner.state().objects[&duplicate].name, "Quiet Bear");
    assert_eq!(vanishing_values(&runner, duplicate), vec![3]);
    assert_eq!(counters(&runner, duplicate, CounterType::Time), 3);

    pass_until(&mut runner, |state| {
        state.active_player == P0 && state.turn_number > 1 && state.phase == Phase::Draw
    });
    assert_eq!(counters(&runner, duplicate, CounterType::Time), 2);
}

/// CR 707.9f: se a criatura copiada já tem desvanecer, vale só o dela.
#[test]
fn flesh_duplicate_keeps_only_the_copied_vanishing() {
    let (runner, duplicate) = flesh_duplicate(Some(5));
    assert_eq!(runner.state().objects[&duplicate].name, "Fading Bear");
    assert_eq!(vanishing_values(&runner, duplicate), vec![5]);
    assert_eq!(counters(&runner, duplicate, CounterType::Time), 5);
}

// ---------------------------------------------------------------------------
// Estáticas e concessões
// ---------------------------------------------------------------------------

/// A criatura tem a palavra-chave agora, depois de recalcular as camadas.
fn has(runner: &mut GameRunner, id: ObjectId, keyword: &Keyword) -> bool {
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&id].has_keyword(keyword)
}

fn activation_index(runner: &GameRunner, id: ObjectId, text: &str) -> usize {
    runner.state().objects[&id]
        .abilities
        .iter()
        .position(|a| a.description.as_deref().is_some_and(|d| d.contains(text)))
        .unwrap_or_else(|| panic!("no ability with {text:?}"))
}

const ARCANE_LIGHTHOUSE: &str = "{T}: Add {C}.\n{1}, {T}: Until end of turn, creatures your opponents control lose hexproof and shroud and can't have hexproof or shroud.";

/// CR 113.11: perde a habilidade agora e nenhum efeito a devolve neste turno; vale para as
/// criaturas de todos os oponentes, não para as suas.
#[test]
fn arcane_lighthouse_keeps_hexproof_and_shroud_off() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let lighthouse = scenario
        .add_land_from_oracle(P0, "Arcane Lighthouse", ARCANE_LIGHTHOUSE)
        .id();
    let mine = scenario
        .add_creature(P0, "My Troll", 2, 2)
        .with_keyword(Keyword::Hexproof)
        .id();
    let theirs = scenario
        .add_creature(P1, "Their Troll", 2, 2)
        .with_keyword(Keyword::Hexproof)
        .id();
    let shrouded = scenario
        .add_creature(PlayerId(2), "Third Shade", 2, 2)
        .with_keyword(Keyword::Shroud)
        .id();
    // Dá resistência a magia de novo: o "não pode ter" precisa vencer.
    let gift = scenario
        .add_spell_to_hand_from_oracle(
            P1,
            "Quick Gift",
            true,
            "Target creature gains hexproof until end of turn.",
        )
        .id();
    scenario.with_mana_pool(P0, mana(ManaType::Colorless, 1));
    for player in 0..3 {
        scenario.with_library_top(PlayerId(player), &["Plains"; 6]);
    }
    let mut runner = scenario.build();
    let index = activation_index(&runner, lighthouse, "can't have");
    runner.activate(lighthouse, index).resolve();
    assert!(!has(&mut runner, theirs, &Keyword::Hexproof));
    assert!(!has(&mut runner, shrouded, &Keyword::Shroud));
    assert!(has(&mut runner, mine, &Keyword::Hexproof));

    runner
        .act(GameAction::PassPriority)
        .expect("P1 gets priority");
    runner.cast(gift).target_object(theirs).resolve();
    assert!(
        !has(&mut runner, theirs, &Keyword::Hexproof),
        "it can't have hexproof this turn"
    );

    let turn = runner.state().turn_number;
    pass_until(&mut runner, |state| state.turn_number > turn);
    assert!(has(&mut runner, theirs, &Keyword::Hexproof));
    assert!(has(&mut runner, shrouded, &Keyword::Shroud));
}

const ARCHON_OF_CORONATION: &str = "Flying\nWhen this creature enters, you become the monarch.\nAs long as you're the monarch, damage doesn't cause you to lose life. (When a creature deals combat damage to you, its controller still becomes the monarch.)";

/// CR 120.3a: o dano é causado (o ataque toma a coroa, o vínculo com a vida funciona), mas só
/// tira vida de quem não está protegido.
#[test]
fn archon_of_coronation_damage_costs_no_life_while_monarch() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P1, "Archon of Coronation", 5, 5, ARCHON_OF_CORONATION);
    let first = scenario
        .add_creature(P0, "Quiet Leech", 3, 3)
        .with_keyword(Keyword::Lifelink)
        .id();
    let burns: Vec<ObjectId> = [P1, PlayerId(2), P1]
        .iter()
        .map(|_| {
            scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    "Quiet Burn",
                    true,
                    "Quiet Burn deals 2 damage to target player.",
                )
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    runner.state_mut().monarch = Some(P1);
    let life = |runner: &GameRunner, player: u8| runner.life(PlayerId(player));
    let start = life(&runner, 1);

    runner.cast(burns[0]).target_player(P1).resolve();
    assert_eq!(life(&runner, 1), start, "burn costs the monarch no life");
    runner.cast(burns[1]).target_player(PlayerId(2)).resolve();
    assert_eq!(life(&runner, 2), start - 2, "others are not protected");

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(first, AttackTarget::Player(P1))])
        .expect("legal attack");
    reach_blocks(&mut runner);
    runner.declare_blockers(&[]).expect("no block");
    pass_until(&mut runner, |state| state.phase == Phase::PostCombatMain);
    assert_eq!(life(&runner, 1), start, "combat damage costs no life");
    assert_eq!(life(&runner, 0), start + 3, "lifelink sees the damage");
    assert_eq!(runner.state().monarch, Some(P0), "and it takes the crown");

    runner.cast(burns[2]).target_player(P1).resolve();
    assert_eq!(life(&runner, 1), start - 2, "no longer the monarch");
}

/// Passa até a declaração de bloqueadores; fichas que entram atacando atacam P1.
fn reach_blocks(runner: &mut GameRunner) {
    for _ in 0..80 {
        let action = match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => return,
            WaitingFor::EntryAttackTargetChoice { .. } => GameAction::ChooseEntryAttackTarget {
                target: AttackTarget::Player(P1),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("no declare blockers step");
}

const CONCERTED_EFFORT: &str = "At the beginning of each upkeep, creatures you control gain flying until end of turn if a creature you control has flying. The same is true for fear, first strike, double strike, landwalk, protection, trample, and vigilance.";

/// CR 608.2h: o que cada um ganha é decidido uma vez, na resolução; travessia de terreno e
/// proteção passam as habilidades concretas que as suas criaturas têm.
#[test]
fn concerted_effort_shares_what_they_have_as_it_resolves() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    scenario.add_enchantment_from_oracle(P0, "Concerted Effort", CONCERTED_EFFORT);
    let bird = scenario
        .add_creature(P0, "Quiet Bird", 1, 1)
        .with_keyword(Keyword::Flying)
        .id();
    scenario
        .add_creature(P0, "Quiet Merfolk", 1, 1)
        .with_keyword(Keyword::Landwalk("Island".to_string()));
    scenario
        .add_creature(P0, "Quiet Knight", 1, 1)
        .with_keyword(Keyword::Protection(ProtectionTarget::Color(ManaColor::Red)));
    // As criaturas do oponente não ensinam nada.
    scenario
        .add_creature(P1, "Their Rhino", 4, 4)
        .with_keyword(Keyword::Trample);
    let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let burn = scenario
        .add_spell_to_hand_from_oracle(
            P1,
            "Quiet Burn",
            true,
            "Quiet Burn deals 1 damage to target creature.",
        )
        .id();
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 6]);
    }
    let mut runner = scenario.build();
    pass_until(&mut runner, |state| {
        state.phase == Phase::Upkeep && !state.stack.is_empty()
    });
    runner.advance_until_stack_empty();
    let island = Keyword::Landwalk("Island".to_string());
    let red = Keyword::Protection(ProtectionTarget::Color(ManaColor::Red));
    for keyword in [&Keyword::Flying, &island, &red] {
        assert!(has(&mut runner, bear, keyword), "{keyword:?}");
    }
    assert!(!has(&mut runner, bear, &Keyword::Trample));
    assert!(!runner.state().objects[&bear]
        .keywords
        .iter()
        .any(|k| matches!(k, Keyword::Unknown(_))));

    // A ave morre depois: o urso continua com o que ganhou.
    if runner.state().priority_player != P1 {
        runner.act(GameAction::PassPriority).expect("P1's priority");
    }
    runner.cast(burn).target_object(bird).resolve();
    assert_ne!(runner.state().objects[&bird].zone, Zone::Battlefield);
    assert!(has(&mut runner, bear, &Keyword::Flying));
}

const KESTIA: &str = "Bestow {3}{G}{W}{U} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nEnchanted creature gets +4/+4.\nWhenever an enchanted creature or enchantment creature you control attacks, draw a card.";

/// CR 303.4b: "an enchanted creature" é qualquer criatura encantada, não só a que Kestia
/// encanta.
#[test]
fn kestia_sees_any_enchanted_or_enchantment_creature_you_control() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let kestia = scenario
        .add_creature_from_oracle(P0, "Kestia, the Cultivator", 4, 4, KESTIA)
        .id();
    let host = scenario.add_creature(P0, "Quiet Host", 2, 2).id();
    let enchanted = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let plain = scenario.add_creature(P0, "Quiet Ox", 2, 2).id();
    let aura = scenario
        .add_enchantment_from_oracle(
            P0,
            "Quiet Mantle",
            "Enchant creature\nEnchanted creature gets +1/+1.",
        )
        .with_subtypes(vec!["Aura"])
        .id();
    scenario.with_library_top(P0, &["Plains"; 8]);
    let mut runner = scenario.build();
    runner.attach_as_bestowed_aura(kestia, host);
    {
        let state = runner.state_mut();
        state.objects.get_mut(&aura).unwrap().attached_to = Some(AttachTarget::Object(enchanted));
        state
            .objects
            .get_mut(&enchanted)
            .unwrap()
            .attachments
            .push(aura);
    }
    let hand = runner.state().players[0].hand.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (host, AttackTarget::Player(P1)),
            (enchanted, AttackTarget::Player(P1)),
            (plain, AttackTarget::Player(P1)),
        ])
        .expect("legal attack");
    settle(&mut runner);
    assert_eq!(runner.state().players[0].hand.len(), hand + 2);
}

/// Resolve a pilha, ordenando gatilhos na ordem dada.
fn settle(runner: &mut GameRunner) {
    for _ in 0..80 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("the stack never settled");
}

const SOULFLAYER: &str = "Delve (Each card you exile from your graveyard while casting this spell pays for {1}.)\nIf a creature card with flying was exiled with this creature's delve ability, this creature has flying. The same is true for first strike, double strike, deathtouch, haste, hexproof, indestructible, lifelink, reach, trample, and vigilance.";

fn soulflayer(delve_creatures: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let flyer = scenario
        .add_creature_to_graveyard(P0, "Quiet Bird", 1, 1)
        .with_keyword(Keyword::Flying)
        .id();
    let leech = scenario
        .add_creature_to_graveyard(P0, "Quiet Leech", 1, 1)
        .with_keyword(Keyword::Lifelink)
        .id();
    // Fica no cemitério: não conta.
    scenario
        .add_creature_to_graveyard(P0, "Quiet Rhino", 4, 4)
        .with_keyword(Keyword::Trample);
    let blanks: Vec<ObjectId> = ["Quiet Ox", "Quiet Cow"]
        .iter()
        .map(|name| scenario.add_creature_to_graveyard(P0, name, 2, 2).id())
        .collect();
    let flayer = scenario
        .add_creature_to_hand(P0, "Soulflayer", 4, 4)
        .from_oracle_text_with_keywords(&["Delve"], SOULFLAYER)
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
        })
        .id();
    scenario.with_mana_pool(P0, mana(ManaType::Black, 4));
    let mut runner = scenario.build();
    let fuel = if delve_creatures {
        vec![flyer, leech]
    } else {
        blanks
    };
    runner.cast(flayer).delve_with(&fuel).resolve();
    assert_eq!(runner.state().objects[&flayer].zone, Zone::Battlefield);
    (runner, flayer)
}

/// CR 607.2q: só contam as cartas exiladas para pagar por ela.
#[test]
fn soulflayer_has_only_the_keywords_of_the_delved_creatures() {
    let (mut runner, flayer) = soulflayer(true);
    assert!(has(&mut runner, flayer, &Keyword::Flying));
    assert!(has(&mut runner, flayer, &Keyword::Lifelink));
    for keyword in [
        Keyword::Trample,
        Keyword::Haste,
        Keyword::Hexproof,
        Keyword::Indestructible,
        Keyword::Deathtouch,
    ] {
        assert!(!has(&mut runner, flayer, &keyword), "{keyword:?}");
    }
}

#[test]
fn soulflayer_with_vanilla_fuel_has_none() {
    let (mut runner, flayer) = soulflayer(false);
    for keyword in [Keyword::Flying, Keyword::Lifelink, Keyword::Vigilance] {
        assert!(!has(&mut runner, flayer, &keyword), "{keyword:?}");
    }
}

const NACATL: &str = "This creature must be blocked by exactly one creature if able.\nWhenever this creature attacks, create X tokens that are copies of it and that are tapped and attacking, where X is the number of creatures defending player controls. Exile the tokens at the beginning of the next end step.";

/// Ataca P1 em mesa de três; devolve os atacantes (o original e as fichas) e os bloqueadores.
fn nacatl_attack(blockers: usize) -> (GameRunner, Vec<ObjectId>, Vec<ObjectId>) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let nacatl = scenario
        .add_creature_from_oracle(P0, "Nacatl War-Pride", 3, 3, NACATL)
        .id();
    let defenders: Vec<ObjectId> = (0..blockers)
        .map(|_| scenario.add_creature(P1, "Quiet Bear", 2, 2).id())
        .collect();
    // As criaturas do terceiro jogador não contam para o X.
    scenario.add_creature(PlayerId(2), "Third Bear", 2, 2);
    for player in 0..3 {
        scenario.with_library_top(PlayerId(player), &["Plains"; 6]);
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(nacatl, AttackTarget::Player(P1))])
        .expect("legal attack");
    reach_blocks(&mut runner);
    let attackers: Vec<ObjectId> = runner
        .state()
        .combat
        .as_ref()
        .expect("combat")
        .attackers
        .iter()
        .map(|info| info.object_id)
        .collect();
    (runner, attackers, defenders)
}

/// CR 509.1c: com duas criaturas, X = 2 fichas e três atacantes; o máximo de exigências
/// cumpridas é um bloqueador em cada um de dois atacantes.
#[test]
fn nacatl_war_pride_wants_exactly_one_blocker_each() {
    let (mut runner, attackers, defenders) = nacatl_attack(2);
    assert_eq!(attackers.len(), 3);
    assert!(runner.declare_blockers(&[]).is_err(), "a block is required");
    assert!(
        runner
            .declare_blockers(&[(defenders[0], attackers[0])])
            .is_err(),
        "the other creature can obey one more requirement"
    );
    assert!(
        runner
            .declare_blockers(&[(defenders[0], attackers[0]), (defenders[1], attackers[0]),])
            .is_err(),
        "two blockers on one attacker obey nothing"
    );
    runner
        .declare_blockers(&[(defenders[0], attackers[0]), (defenders[1], attackers[2])])
        .expect("one blocker each");
}

/// A busca da declaração máxima não pode explodir com muitas fichas.
#[test]
fn nacatl_war_pride_against_a_wide_board_stays_fast() {
    let (mut runner, attackers, defenders) = nacatl_attack(12);
    assert_eq!(attackers.len(), 13);
    let start = std::time::Instant::now();
    let mut crowded: Vec<_> = defenders.iter().copied().zip(attackers.clone()).collect();
    crowded[11].1 = attackers[0];
    assert!(runner.declare_blockers(&crowded).is_err());
    let spread: Vec<_> = defenders.iter().copied().zip(attackers).collect();
    runner.declare_blockers(&spread).expect("one blocker each");
    assert!(start.elapsed().as_secs() < 20, "took {:?}", start.elapsed());
}

const MARCH: &str = "Choose a nonbasic land type. Each land you control of that type becomes a copy of target creature you control until end of turn and gains haste until end of turn.\nFlashback {4}{U}";

/// Os terrenos do tipo escolhido viram a criatura com ímpeto e voltam no fim do turno; os
/// outros terrenos e os do oponente ficam como estão.
#[test]
fn march_from_velis_vel_copies_have_haste() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let gates: Vec<ObjectId> = [P0, P0, P1]
        .iter()
        .map(|player| {
            scenario
                .add_land(*player, "Quiet Gate")
                .with_subtypes(vec!["Gate"])
                .id()
        })
        .collect();
    let plain = scenario
        .add_land(P0, "Quiet Cave")
        .with_subtypes(vec!["Cave"])
        .id();
    let march = scenario
        .add_spell_to_hand_from_oracle(P0, "March from Velis Vel", false, MARCH)
        .id();
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 6]);
    }
    let mut runner = scenario.build();
    runner
        .cast(march)
        .target_object(bear)
        .choose_option("Gate")
        .resolve();
    for gate in &gates[..2] {
        let object = &runner.state().objects[gate];
        assert_eq!(object.name, "Quiet Bear");
        assert!(object.has_keyword(&Keyword::Haste));
    }
    assert!(!runner.state().objects[&bear].has_keyword(&Keyword::Haste));
    assert_eq!(runner.state().objects[&gates[2]].name, "Quiet Gate");
    assert_eq!(runner.state().objects[&plain].name, "Quiet Cave");
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (gates[0], AttackTarget::Player(P1)),
            (gates[1], AttackTarget::Player(P1)),
        ])
        .expect("haste lets them attack");

    let turn = runner.state().turn_number;
    pass_until(&mut runner, |state| state.turn_number > turn);
    let object = &runner.state().objects[&gates[0]];
    assert_eq!(object.name, "Quiet Gate");
    assert!(!object.has_keyword(&Keyword::Haste));
}

const MAGES_ATTENDANT: &str = "When this creature enters, create a 1/1 blue Wizard creature token with \"{1}, Sacrifice this token: Counter target noncreature spell unless its controller pays {1}.\"";

fn mages_attendant(opponent_pays: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let attendant = scenario
        .add_creature_to_hand_from_oracle(P0, "Mage's Attendant", 3, 2, MAGES_ATTENDANT)
        .id();
    let gain = scenario
        .add_spell_to_hand_from_oracle(P1, "Quiet Rest", true, "You gain 4 life.")
        .id();
    scenario.with_mana_pool(P0, mana(ManaType::Colorless, 1));
    scenario.with_mana_pool(P1, mana(ManaType::Colorless, 1));
    let mut runner = scenario.build();
    runner.cast(attendant).resolve();
    let wizards: Vec<ObjectId> = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| runner.state().objects[id].is_token)
        .collect();
    assert_eq!(wizards.len(), 1, "the entry asks for no payment");
    let wizard = wizards[0];
    runner.act(GameAction::PassPriority).expect("P1's priority");
    let card_id = runner.state().objects[&gain].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: gain,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
    runner.act(GameAction::PassPriority).expect("P0's priority");
    runner
        .act(GameAction::ActivateAbility {
            source_id: wizard,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the token has the ability");
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                return (runner, wizard, gain)
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::UnlessPayment { .. } => GameAction::PayUnlessCost { pay: opponent_pays },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(gain)),
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("the stack never settled");
}

/// CR 118.12: o "a menos que pague" é da habilidade da ficha, não da entrada da criatura.
#[test]
fn mages_attendant_token_counters_unless_paid() {
    let (runner, wizard, _) = mages_attendant(false);
    assert!(runner
        .state()
        .objects
        .get(&wizard)
        .is_none_or(|o| o.zone != Zone::Battlefield));
    assert_eq!(runner.life(P1), 20, "countered");
    let (runner, ..) = mages_attendant(true);
    assert_eq!(runner.life(P1), 24, "paid for");
}

const IDRIS: &str = "Vanishing 3\nImprint — When Idris enters, exile another artifact you control until Idris leaves the battlefield.\nIdris has all activated and triggered abilities of the exiled card and gets +X/+X, where X is the exiled card's mana value.";

/// CR 113.3 + CR 607.2a: tem as habilidades da carta exilada enquanto ela está exilada.
#[test]
fn idris_has_the_abilities_of_the_exiled_artifact() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let relic = scenario
        .add_artifact_from_oracle(
            P0,
            "Quiet Relic",
            "Whenever you gain life, draw a card.\n{0}: You gain 1 life. Activate only once each turn.",
        )
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![],
        })
        .id();
    let idris = scenario
        .add_creature_to_hand(P0, "Idris, Soul of the TARDIS", 3, 3)
        .from_oracle_text_with_keywords(&["Vanishing"], IDRIS)
        .id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Doom", true, "Destroy target creature.")
        .id();
    scenario.with_library_top(P0, &["Plains"; 6]);
    let mut runner = scenario.build();
    runner.cast(idris).resolve();
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::EffectZoneChoice { .. } => Some(GameAction::SelectCards { cards: vec![relic] }),
        _ => None,
    });
    assert_eq!(runner.state().objects[&relic].zone, Zone::Exile);
    let object = &runner.state().objects[&idris];
    assert_eq!((object.power, object.toughness), (Some(7), Some(7)));
    assert_eq!(counters(&runner, idris, CounterType::Time), 3);

    let hand = runner.state().players[0].hand.len();
    let index = activation_index(&runner, idris, "You gain 1 life");
    runner.activate(idris, index).resolve();
    settle(&mut runner);
    assert_eq!(runner.life(P0), 21, "the activated ability");
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand + 1,
        "the triggered ability"
    );

    runner.cast(kill).target_object(idris).resolve();
    settle(&mut runner);
    assert_eq!(runner.state().objects[&relic].zone, Zone::Battlefield);
}

/// Como [`settle`], com respostas próprias para outros pedidos.
fn settle_with(runner: &mut GameRunner, mut answer: impl FnMut(&WaitingFor) -> Option<GameAction>) {
    for _ in 0..80 {
        let waiting = runner.state().waiting_for.clone();
        let action = match (answer(&waiting), &waiting) {
            (Some(action), _) => action,
            (None, WaitingFor::Priority { .. }) if runner.state().stack.is_empty() => return,
            (None, WaitingFor::Priority { .. }) => GameAction::PassPriority,
            (None, WaitingFor::OrderTriggers { triggers, .. }) => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            (None, other) => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("the stack never settled");
}

// ---------------------------------------------------------------------------
// Condições e escolhas
// ---------------------------------------------------------------------------

const VORACIOUS: &str =
    "Flying, vigilance\nWhenever you cast a spell with one or more targets, draw that many cards.";

/// CR 601.2c: compra uma carta por alvo da mágica; sem alvo não desencadeia.
#[test]
fn voracious_bibliophile_draws_one_card_per_target() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Voracious Bibliophile", 3, 3, VORACIOUS);
    let bears: Vec<ObjectId> = (0..2)
        .map(|_| scenario.add_creature(P1, "Quiet Bear", 2, 2).id())
        .collect();
    let pair = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Quiet Growth",
            true,
            "Up to two target creatures each get +1/+1 until end of turn.",
        )
        .id();
    let one = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Quiet Burn",
            true,
            "Quiet Burn deals 1 damage to target player.",
        )
        .id();
    let none = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Rest", true, "You gain 4 life.")
        .id();
    let creature = scenario.add_creature_to_hand(P0, "Quiet Ox", 2, 2).id();
    scenario.with_library_top(P0, &["Plains"; 10]);
    let mut runner = scenario.build();
    // Cada mágica sai da mão; o que sobra é o que foi comprado.
    for (spell, drawn, targets) in [
        (pair, 2, bears.clone()),
        (none, 0, vec![]),
        (creature, 0, vec![]),
    ] {
        let hand = runner.state().players[0].hand.len();
        runner.cast(spell).target_objects(&targets).resolve();
        settle(&mut runner);
        assert_eq!(
            runner.state().players[0].hand.len() + 1,
            hand + drawn,
            "{drawn}"
        );
    }
    let hand = runner.state().players[0].hand.len();
    runner.cast(one).target_player(PlayerId(2)).resolve();
    settle(&mut runner);
    assert_eq!(runner.state().players[0].hand.len(), hand);
}

const DEMONIC_COVENANT: &str = "Whenever one or more Demons you control attack a player, you draw a card and lose 1 life.\nAt the beginning of your end step, create a 5/5 black Demon creature token with flying, then mill two cards. If two cards that share all their card types were milled this way, sacrifice this enchantment.";

/// Tipos das duas cartas trituradas → o encantamento ainda está no campo?
fn demonic_covenant_survives(milled: [&[&str]; 2]) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    let covenant = scenario
        .add_enchantment_from_oracle(P0, "Demonic Covenant", DEMONIC_COVENANT)
        .id();
    scenario.with_library_top(P0, &["Plains"; 4]);
    for types in milled {
        let mut card = scenario.add_creature_to_library_top(P0, "Quiet Card", 1, 1);
        match types {
            ["Creature"] => {}
            ["Artifact"] => {
                card.as_artifact();
            }
            ["Artifact", "Creature"] => {
                card.as_artifact_creature();
            }
            ["Land"] => {
                card.as_land();
            }
            other => panic!("{other:?}"),
        }
    }
    let mut runner = scenario.build();
    pass_until(&mut runner, |state| {
        state.phase == Phase::End && !state.stack.is_empty()
    });
    settle(&mut runner);
    assert_eq!(runner.state().players[0].graveyard.len() as u32, {
        let gone = runner.state().objects[&covenant].zone == Zone::Graveyard;
        2 + u32::from(gone)
    });
    assert_eq!(
        runner
            .state()
            .battlefield
            .iter()
            .filter(|id| runner.state().objects[id].is_token)
            .count(),
        1
    );
    runner.state().objects[&covenant].zone == Zone::Battlefield
}

/// CR 205.2a: só cartas com exatamente os mesmos tipos o sacrificam.
#[test]
fn demonic_covenant_is_sacrificed_only_on_the_same_card_types() {
    assert!(!demonic_covenant_survives([&["Creature"], &["Creature"]]));
    assert!(!demonic_covenant_survives([&["Land"], &["Land"]]));
    assert!(!demonic_covenant_survives([
        &["Artifact", "Creature"],
        &["Artifact", "Creature"]
    ]));
    assert!(demonic_covenant_survives([&["Creature"], &["Land"]]));
    assert!(demonic_covenant_survives([
        &["Artifact", "Creature"],
        &["Creature"]
    ]));
    assert!(demonic_covenant_survives([
        &["Artifact"],
        &["Artifact", "Creature"]
    ]));
}

const RINGHART_CREST: &str = "As The Ringhart Crest enters, choose a creature type.\n{T}: Add {G}. Spend this mana only to cast a creature spell of the chosen type or a legendary creature spell.";

/// CR 106.6: a mana paga criaturas do tipo escolhido e criaturas lendárias, e só elas.
#[test]
fn ringhart_crest_mana_pays_for_legendary_creatures_too() {
    for (subtype, legendary, castable) in [
        ("Elf", false, true),
        ("Bear", true, true),
        ("Elf", true, true),
        ("Bear", false, false),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let crest = scenario
            .add_artifact_from_oracle(P0, "The Ringhart Crest", RINGHART_CREST)
            .id();
        let mut card = scenario.add_creature_to_hand(P0, "Quiet Friend", 2, 2);
        card.with_subtypes(vec![subtype])
            .with_mana_cost(ManaCost::Cost {
                generic: 0,
                shards: vec![ManaCostShard::Green],
            });
        if legendary {
            card.as_legendary();
        }
        let friend = card.id();
        let mut runner = scenario.build();
        runner
            .state_mut()
            .objects
            .get_mut(&crest)
            .unwrap()
            .chosen_attributes = vec![ChosenAttribute::CreatureType("Elf".to_string())];
        let cast = runner.cast(friend).try_resolve().is_ok()
            && runner.state().objects[&friend].zone == Zone::Battlefield;
        assert_eq!(cast, castable, "{subtype} legendary={legendary}");
    }
    // A mana não paga uma mágica lendária que não é criatura.
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let crest = scenario
        .add_artifact_from_oracle(P0, "The Ringhart Crest", RINGHART_CREST)
        .id();
    let relic = {
        let mut card =
            scenario.add_artifact_to_hand_from_oracle(P0, "Quiet Relic", "{T}: You gain 1 life.");
        card.with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![],
        })
        .as_legendary();
        card.id()
    };
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&crest)
        .unwrap()
        .chosen_attributes = vec![ChosenAttribute::CreatureType("Elf".to_string())];
    assert!(
        runner.cast(relic).try_resolve().is_err()
            || runner.state().objects[&relic].zone != Zone::Battlefield
    );
}

const CURSE_OF_INERTIA: &str = "Enchant player\nWhenever a player attacks enchanted player with one or more creatures, that attacking player may tap or untap target permanent of their choice.";

/// Mesa de três: a maldição é de P0, encanta P1, e quem ataca é P2.
fn curse_of_inertia(accept: bool, branch: usize) -> (GameRunner, ObjectId, ObjectId) {
    let attacker_player = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let curse = scenario
        .add_enchantment_from_oracle(P0, "Curse of Inertia", CURSE_OF_INERTIA)
        .with_subtypes(vec!["Aura", "Curse"])
        .id();
    let attackers: Vec<ObjectId> = (0..2)
        .map(|_| {
            scenario
                .add_creature(attacker_player, "Quiet Bear", 2, 2)
                .id()
        })
        .collect();
    let wall = scenario.add_creature(P1, "Quiet Wall", 0, 4).id();
    for player in 0..3 {
        scenario.with_library_top(PlayerId(player), &["Plains"; 6]);
    }
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&curse)
        .unwrap()
        .attached_to = Some(AttachTarget::Player(P1));
    runner.state_mut().layers_dirty.mark_full();
    pass_until(&mut runner, |state| {
        state.active_player == attacker_player && state.phase == Phase::PreCombatMain
    });
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (attackers[0], AttackTarget::Player(P1)),
            (attackers[1], AttackTarget::Player(P1)),
        ])
        .expect("legal attack");
    let target = if branch == 0 { wall } else { attackers[0] };
    let mut triggers = 0;
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::TriggerTargetSelection { player, .. } => {
            assert_eq!(*player, attacker_player, "the attacker chooses the target");
            triggers += 1;
            Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(target)),
            })
        }
        WaitingFor::OptionalEffectChoice { player, .. } => {
            assert_eq!(*player, attacker_player, "the attacker decides");
            Some(GameAction::DecideOptionalEffect { accept })
        }
        WaitingFor::ChooseOneOfBranch { player, .. } => {
            assert_eq!(*player, attacker_player, "the attacker picks tap or untap");
            Some(GameAction::ChooseBranch { index: branch })
        }
        _ => None,
    });
    assert_eq!(triggers, 1, "one trigger for the whole attack");
    (runner, wall, attackers[0])
}

/// CR 608.2d: quem ataca escolhe o alvo, decide e escolhe entre virar e desvirar.
#[test]
fn curse_of_inertia_lets_the_attacker_tap_or_untap() {
    let (runner, wall, _) = curse_of_inertia(true, 0);
    assert!(runner.state().objects[&wall].tapped);
    let (runner, _, attacker) = curse_of_inertia(true, 1);
    assert!(!runner.state().objects[&attacker].tapped, "untapped");
    let (runner, wall, _) = curse_of_inertia(false, 0);
    assert!(!runner.state().objects[&wall].tapped, "declined");
}

const SWORD_OF_HOURS: &str = "Whenever equipped creature attacks, put a +1/+1 counter on it.\nWhenever equipped creature deals combat damage, roll a d12. If the result is greater than the damage dealt or the result is 12, double the number of +1/+1 counters on that creature.\nEquip {2}";

/// Ataca com base `power` e devolve (dano, resultado do dado, marcadores no fim).
fn sword_of_hours(power: i32, seed: u64) -> (u32, u8, u32) {
    let mut scenario = GameScenario::new_n_player(2, seed);
    scenario.at_phase(Phase::PreCombatMain);
    let sword = scenario
        .add_artifact_from_oracle(P0, "Sword of Hours", SWORD_OF_HOURS)
        .with_subtypes(vec!["Equipment"])
        .id();
    let bearer = scenario.add_creature(P0, "Quiet Squire", power, 4).id();
    scenario.with_life(P1, 60);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 6]);
    }
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&sword).unwrap().attached_to = Some(AttachTarget::Object(bearer));
        state
            .objects
            .get_mut(&bearer)
            .unwrap()
            .attachments
            .push(sword);
        state.layers_dirty.mark_full();
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bearer, AttackTarget::Player(P1))])
        .expect("legal attack");
    let mut rolled = None;
    for _ in 0..80 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            _ => GameAction::PassPriority,
        };
        for event in runner.act(action).expect("legal").events {
            if let GameEvent::DieRolled { result, .. } = event {
                assert!(rolled.replace(result.expect("a face")).is_none());
            }
        }
    }
    (
        (60 - runner.life(P1)) as u32,
        rolled.expect("the die was rolled"),
        counters(&runner, bearer, CounterType::Plus1Plus1),
    )
}

/// CR 706.2: dobra só quando o resultado passa do dano causado ou é 12.
#[test]
fn sword_of_hours_doubles_only_on_a_high_roll() {
    let (mut doubled, mut kept) = (0, 0);
    for seed in 0..40 {
        let (damage, roll, counters) = sword_of_hours(5, seed);
        assert_eq!(damage, 6);
        let expected = if u32::from(roll) > damage { 2 } else { 1 };
        assert_eq!(counters, expected, "rolled {roll}");
        if expected == 2 {
            doubled += 1;
        } else {
            kept += 1;
        }
    }
    assert!(doubled > 0 && kept > 0, "{doubled} {kept}");

    // Com dano 14 só o 12 dobra.
    let mut twelves = 0;
    for seed in 0..80 {
        let (damage, roll, counters) = sword_of_hours(13, seed);
        assert_eq!(damage, 14);
        assert_eq!(counters, if roll == 12 { 2 } else { 1 }, "rolled {roll}");
        twelves += u32::from(roll == 12);
    }
    assert!(twelves > 0);
}

const SHIFTING_SHADOW: &str = "Enchant creature\nEnchanted creature has haste and \"At the beginning of your upkeep, destroy this creature. Reveal cards from the top of your library until you reveal a creature card. Put that card onto the battlefield and attach Shifting Shadow to it, then put all other cards revealed this way on the bottom of your library in a random order.\"";

/// A aura passa para a criatura revelada antes de as ações baseadas em estado a verem solta.
#[test]
fn shifting_shadow_moves_to_the_revealed_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    let first = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let shadow = scenario
        .add_enchantment_from_oracle(P0, "Shifting Shadow", SHIFTING_SHADOW)
        .with_subtypes(vec!["Aura"])
        .id();
    scenario.with_library_top(P0, &["Plains"; 6]);
    let second = scenario
        .add_creature_to_library_top(P0, "Quiet Ox", 3, 3)
        .id();
    scenario.with_library_top(P0, &["Island", "Swamp"]);
    scenario.with_library_top(P1, &["Plains"; 6]);
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&shadow).unwrap().attached_to = Some(AttachTarget::Object(first));
        state
            .objects
            .get_mut(&first)
            .unwrap()
            .attachments
            .push(shadow);
        state.layers_dirty.mark_full();
    }
    pass_until(&mut runner, |state| {
        state.active_player == P0 && state.phase == Phase::Upkeep && !state.stack.is_empty()
    });
    settle(&mut runner);
    assert_eq!(runner.state().objects[&first].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&second].zone, Zone::Battlefield);
    let object = &runner.state().objects[&shadow];
    assert_eq!(object.zone, Zone::Battlefield);
    assert_eq!(object.attached_to, Some(AttachTarget::Object(second)));
    assert!(has(&mut runner, second, &Keyword::Haste));
}
