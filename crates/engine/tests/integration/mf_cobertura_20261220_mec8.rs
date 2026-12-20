//! Cobertura do motor, bloco mec8 (sessão manual de 20/12/2026): área de mana
//! e custos. Cada correção tem um teste que joga a carta e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

// ── "pay one or more {E}" ───────────────────────────────────────────────────

fn colorless() -> ManaUnit {
    ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![])
}

fn energy(state: &GameState, player: PlayerId) -> u32 {
    state.players[player.0 as usize].energy
}

fn set_energy(runner: &mut GameRunner, player: PlayerId, amount: u32) {
    runner.state_mut().players[player.0 as usize].energy = amount;
}

fn library(s: &mut GameScenario) {
    let cards: Vec<&str> = vec!["Island"; 10];
    s.with_library_top(P0, &cards);
    s.with_library_top(P1, &cards);
}

/// Responde os prompts de uma resolução: "you may" aceita quando `pay` é
/// `Some`, o valor de energia é `pay`, e a pilha é resolvida até esvaziar.
/// Devolve o (min, max) do prompt de pagamento, se apareceu.
fn settle(runner: &mut GameRunner, pay: Option<u32>) -> Option<(u32, u32)> {
    let mut offered = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect {
                        accept: pay.is_some(),
                    })
                    .expect("answer the optional");
            }
            WaitingFor::PayAmountChoice { min, max, .. } => {
                offered = Some((min, max));
                runner
                    .act(GameAction::SubmitPayAmount {
                        amount: pay.expect("payment prompt only after accepting"),
                    })
                    .expect("submit the energy payment");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.pass_both_players();
            }
            _ => break,
        }
    }
    offered
}

fn pump(mana: u32) -> Vec<ManaUnit> {
    (0..mana).map(|_| colorless()).collect()
}

const LOCALIZED_DESTRUCTION: &str = "You get {E} (an energy counter), then you may pay one or more {E}. If you do, each creature you control with power equal to the amount of {E} paid this way gains indestructible until end of turn.\nDestroy all creatures.";

struct DestructionBoard {
    runner: GameRunner,
    spell: ObjectId,
    one: ObjectId,
    two: ObjectId,
    three: ObjectId,
    theirs_two: ObjectId,
}

fn destruction_board() -> DestructionBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    library(&mut s);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Localized Destruction", false, LOCALIZED_DESTRUCTION)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    s.with_mana_pool(P0, pump(2));
    let one = s.add_creature(P0, "One", 1, 1).id();
    let two = s.add_creature(P0, "Two", 2, 2).id();
    let three = s.add_creature(P0, "Three", 3, 3).id();
    let theirs_two = s.add_creature(P1, "Their Two", 2, 2).id();
    let mut runner = s.build();
    set_energy(&mut runner, P0, 1);
    DestructionBoard {
        runner,
        spell,
        one,
        two,
        three,
        theirs_two,
    }
}

fn on_battlefield(state: &GameState, id: ObjectId) -> bool {
    state
        .objects
        .get(&id)
        .is_some_and(|o| o.zone == Zone::Battlefield)
}

#[test]
fn localized_destruction_saves_only_your_creatures_with_power_equal_to_the_energy_paid() {
    let mut b = destruction_board();
    b.runner
        .act(GameAction::CastSpell {
            object_id: b.spell,
            card_id: b.runner.state().objects[&b.spell].card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast");
    let offered = settle(&mut b.runner, Some(2));
    // CR 107.1c: "one or more" oferece 1..=2 (1 que tinha + 1 que ganhou).
    assert_eq!(offered, Some((1, 2)));
    let st = b.runner.state();
    assert_eq!(energy(st, P0), 0);
    assert!(
        on_battlefield(st, b.two),
        "power 2 = 2 paid: indestructible"
    );
    assert!(!on_battlefield(st, b.one));
    assert!(!on_battlefield(st, b.three));
    assert!(
        !on_battlefield(st, b.theirs_two),
        "only creatures you control"
    );
}

#[test]
fn localized_destruction_declined_destroys_everything() {
    let mut b = destruction_board();
    b.runner
        .act(GameAction::CastSpell {
            object_id: b.spell,
            card_id: b.runner.state().objects[&b.spell].card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast");
    assert_eq!(settle(&mut b.runner, None), None);
    let st = b.runner.state();
    assert_eq!(energy(st, P0), 2);
    for id in [b.one, b.two, b.three, b.theirs_two] {
        assert!(!on_battlefield(st, id));
    }
}

#[test]
fn paying_zero_is_not_one_or_more() {
    let mut b = destruction_board();
    b.runner
        .act(GameAction::CastSpell {
            object_id: b.spell,
            card_id: b.runner.state().objects[&b.spell].card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast");
    for _ in 0..10 {
        match b.runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                b.runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .unwrap();
            }
            WaitingFor::PayAmountChoice { .. } => break,
            WaitingFor::Priority { .. } => b.runner.pass_both_players(),
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(b
        .runner
        .act(GameAction::SubmitPayAmount { amount: 0 })
        .is_err());
}

const AETHER_REFINERY: &str = "If you would get one or more {E} (energy counters), you get twice that many {E} instead.\n{T}: You get {E}, then you may pay one or more {E}. If you do, create an X/X black Aetherborn creature token, where X is the amount of {E} paid this way.";

fn aetherborn(state: &GameState) -> Vec<(i32, i32)> {
    state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|o| o.name == "Aetherborn")
        .map(|o| (o.power.unwrap_or(0), o.toughness.unwrap_or(0)))
        .collect()
}

fn refinery_board() -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    library(&mut s);
    let refinery = s
        .add_creature_from_oracle(P0, "Aether Refinery", 0, 0, AETHER_REFINERY)
        .as_artifact()
        .id();
    let runner = s.build();
    (runner, refinery)
}

#[test]
fn aether_refinery_doubles_energy_and_makes_an_aetherborn_of_the_paid_size() {
    let (mut runner, refinery) = refinery_board();
    runner
        .act(GameAction::ActivateAbility {
            source_id: refinery,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activate");
    let offered = settle(&mut runner, Some(2));
    // CR 614.1a: o {E} da habilidade vira {E}{E} pela substituição.
    assert_eq!(offered, Some((1, 2)));
    assert_eq!(energy(runner.state(), P0), 0);
    assert_eq!(aetherborn(runner.state()), vec![(2, 2)]);
}

#[test]
fn aether_refinery_declined_keeps_the_doubled_energy() {
    let (mut runner, refinery) = refinery_board();
    runner
        .act(GameAction::ActivateAbility {
            source_id: refinery,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activate");
    assert_eq!(settle(&mut runner, None), None);
    assert_eq!(energy(runner.state(), P0), 2);
    assert!(aetherborn(runner.state()).is_empty());
}

const TERRITORIAL_AETHERKITE: &str = "Flying, haste\nWhen this creature enters, you get {E}{E} (two energy counters). Then you may pay one or more {E}. When you do, this creature deals that much damage to each other creature.";

fn aetherkite_board() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    library(&mut s);
    let kite = s
        .add_creature_to_hand_from_oracle(
            P0,
            "Territorial Aetherkite",
            6,
            5,
            TERRITORIAL_AETHERKITE,
        )
        .with_mana_cost(ManaCost::generic(2))
        .id();
    s.with_mana_pool(P0, pump(2));
    let small = s.add_creature(P1, "Small", 1, 1).id();
    let big = s.add_creature(P1, "Big", 3, 3).id();
    (s.build(), kite, small, big)
}

#[test]
fn territorial_aetherkite_deals_the_energy_paid_to_each_other_creature() {
    let (mut runner, kite, small, big) = aetherkite_board();
    let card_id = runner.state().objects[&kite].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: kite,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast");
    let offered = settle(&mut runner, Some(2));
    assert_eq!(offered, Some((1, 2)));
    let st = runner.state();
    assert!(!on_battlefield(st, small));
    assert!(on_battlefield(st, big));
    assert_eq!(st.objects[&big].damage_marked, 2);
    assert_eq!(st.objects[&kite].damage_marked, 0, "each OTHER creature");
}

#[test]
fn territorial_aetherkite_declined_deals_no_damage() {
    let (mut runner, kite, small, _) = aetherkite_board();
    let card_id = runner.state().objects[&kite].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: kite,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast");
    assert_eq!(settle(&mut runner, None), None);
    assert!(on_battlefield(runner.state(), small));
    assert_eq!(energy(runner.state(), P0), 2);
}

const RAMPAGING_AETHERHOOD: &str = "Trample, ward {2}\nAt the beginning of your upkeep, you get an amount of {E} (energy counters) equal to this creature's power. Then you may pay one or more {E}. If you do, put that many +1/+1 counters on this creature.";

fn hydra_board() -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::Untap);
    library(&mut s);
    let hydra = s
        .add_creature_from_oracle(P0, "Rampaging Aetherhood", 4, 4, RAMPAGING_AETHERHOOD)
        .id();
    (s.build(), hydra)
}

fn plus_counters(state: &GameState, id: ObjectId) -> u32 {
    state.objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn rampaging_aetherhood_turns_paid_energy_into_counters() {
    let (mut runner, hydra) = hydra_board();
    runner.advance_to_upkeep();
    let offered = settle(&mut runner, Some(3));
    assert_eq!(offered, Some((1, 4)), "power 4 gives four energy");
    assert_eq!(plus_counters(runner.state(), hydra), 3);
    assert_eq!(energy(runner.state(), P0), 1);
}

#[test]
fn rampaging_aetherhood_declined_keeps_the_energy() {
    let (mut runner, hydra) = hydra_board();
    runner.advance_to_upkeep();
    assert_eq!(settle(&mut runner, None), None);
    assert_eq!(plus_counters(runner.state(), hydra), 0);
    assert_eq!(energy(runner.state(), P0), 4);
}

const PIA_NALAAR: &str = "Whenever one or more artifact creatures you control deal combat damage to a player, you get {E}{E} (two energy counters).\nAt the beginning of your end step, you may pay one or more {E}. If you do, create an X/X colorless Vehicle artifact token named Nalaar Aetherjet with flying and crew 2, where X is the amount of {E} paid this way.";

fn aetherjets(state: &GameState) -> Vec<(i32, i32)> {
    state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|o| o.name == "Nalaar Aetherjet")
        .map(|o| (o.power.unwrap_or(0), o.toughness.unwrap_or(0)))
        .collect()
}

fn pia_board(start_energy: u32) -> GameRunner {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    library(&mut s);
    s.add_creature_from_oracle(P0, "Pia Nalaar, Chief Mechanic", 2, 4, PIA_NALAAR);
    let mut runner = s.build();
    set_energy(&mut runner, P0, start_energy);
    runner
}

#[test]
fn pia_nalaar_end_step_makes_an_aetherjet_of_the_paid_size() {
    let mut runner = pia_board(3);
    runner.advance_to_end_step();
    let offered = settle(&mut runner, Some(3));
    assert_eq!(offered, Some((1, 3)));
    assert_eq!(aetherjets(runner.state()), vec![(3, 3)]);
    assert_eq!(energy(runner.state(), P0), 0);
}

#[test]
fn pia_nalaar_without_energy_makes_nothing() {
    // Controle: sem {E} não há como pagar "one or more"; nenhuma ficha 0/0.
    let mut runner = pia_board(0);
    runner.advance_to_end_step();
    settle(&mut runner, Some(1));
    assert!(aetherjets(runner.state()).is_empty());
}

// ── "you may pay {X} … X can't be greater than <life this turn>" ────────────

const SHANNA: &str = "Lifelink\nAt the beginning of your end step, you may pay {X}. If you do, draw X cards. X can't be greater than the amount of life you gained this turn.";
const MORTARION: &str = "Flying\nPrimarch of the Death Guard — At the beginning of your end step, you may pay {X}. If you do, create X 2/2 black Astartes Warrior creature tokens with menace. X can't be greater than the amount of life you lost this turn.";

/// Criatura com o gatilho de fim de turno, `lands` terrenos e o histórico de
/// vida do turno já registrado.
fn x_cap_board(name: &str, oracle: &str, lands: usize, gained: u32, lost: u32) -> GameRunner {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    library(&mut s);
    s.add_creature_from_oracle(P0, name, 3, 3, oracle);
    for _ in 0..lands {
        s.add_basic_land(P0, engine::types::mana::ManaColor::White);
    }
    let mut runner = s.build();
    let player = &mut runner.state_mut().players[0];
    player.life_gained_this_turn = gained;
    player.life_lost_this_turn = lost;
    runner
}

fn hand_len(state: &GameState) -> usize {
    state.players[0].hand.len()
}

fn astartes(state: &GameState) -> Vec<ObjectId> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            state.objects.get(id).is_some_and(|o| {
                o.name == "Astartes Warrior"
                    && o.power == Some(2)
                    && o.toughness == Some(2)
                    && o.has_keyword(&engine::types::keywords::Keyword::Menace)
            })
        })
        .collect()
}

#[test]
fn shanna_draws_x_capped_by_life_gained_this_turn() {
    let mut runner = x_cap_board("Shanna, Purifying Blade", SHANNA, 5, 2, 0);
    let before = hand_len(runner.state());
    runner.advance_to_end_step();
    let offered = settle(&mut runner, Some(2));
    assert_eq!(offered, Some((0, 2)), "five lands, but only 2 life gained");
    assert_eq!(hand_len(runner.state()), before + 2);
}

#[test]
fn shanna_x_is_also_capped_by_available_mana() {
    // Controle: ganhou 5 de vida, mas só há 3 terrenos para pagar.
    let mut runner = x_cap_board("Shanna, Purifying Blade", SHANNA, 3, 5, 0);
    runner.advance_to_end_step();
    let offered = settle(&mut runner, Some(3));
    assert_eq!(offered, Some((0, 3)));
}

#[test]
fn shanna_without_life_gained_draws_nothing() {
    // Controle: sem vida ganha no turno, o único X possível é 0.
    let mut runner = x_cap_board("Shanna, Purifying Blade", SHANNA, 4, 0, 0);
    let before = hand_len(runner.state());
    runner.advance_to_end_step();
    let offered = settle(&mut runner, Some(0));
    assert_eq!(offered, Some((0, 0)));
    assert_eq!(hand_len(runner.state()), before);
}

#[test]
fn mortarion_creates_x_astartes_capped_by_life_lost_this_turn() {
    let mut runner = x_cap_board("Mortarion, Daemon Primarch", MORTARION, 6, 4, 3);
    runner.advance_to_end_step();
    let offered = settle(&mut runner, Some(3));
    assert_eq!(
        offered,
        Some((0, 3)),
        "life lost (3) caps X, not life gained"
    );
    assert_eq!(astartes(runner.state()).len(), 3);
}

#[test]
fn mortarion_declined_creates_nothing() {
    let mut runner = x_cap_board("Mortarion, Daemon Primarch", MORTARION, 6, 0, 3);
    runner.advance_to_end_step();
    assert_eq!(settle(&mut runner, None), None);
    assert!(astartes(runner.state()).is_empty());
}

// ── "Whenever equipped creature becomes blocked, it deals N damage …" ───────

const TORMENTORS_HELM: &str = "Equipped creature gets +1/+1.\nWhenever equipped creature becomes blocked, it deals 1 damage to defending player.\nEquip {1}";
const TRAILBLAZERS_TORCH: &str = "When this Equipment enters, you take the initiative.\nWhenever equipped creature becomes blocked, it deals 2 damage to each creature blocking it.\nEquip {1}";
const SIMIAN_SLING: &str = "Equipped creature gets +1/+1.\nWhenever this creature or equipped creature becomes blocked, it deals 1 damage to defending player.\nReconfigure {2}";

fn combat_drive(r: &mut GameRunner, stop: impl Fn(&GameRunner) -> bool) {
    for _ in 0..300 {
        if stop(r) {
            return;
        }
        match r.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                r.act(GameAction::PassPriority).expect("pass priority");
            }
            WaitingFor::OrderTriggers { triggers, .. } => {
                r.act(GameAction::OrderTriggers {
                    order: (0..triggers.len()).collect(),
                })
                .expect("order triggers");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("combat never reached the expected point");
}

fn attach_to(r: &mut GameRunner, equipment: ObjectId, host: ObjectId) {
    use engine::game::game_object::AttachTarget;
    let state = r.state_mut();
    state.objects.get_mut(&equipment).unwrap().attached_to = Some(AttachTarget::Object(host));
    state
        .objects
        .get_mut(&host)
        .unwrap()
        .attachments
        .push(equipment);
    state.layers_dirty.mark_full();
}

/// Ataca o P1 com `attacker`; o P1 bloqueia com `blockers`; resolve a pilha
/// do passo de bloqueio (antes do dano de combate).
fn attack_and_block(r: &mut GameRunner, attacker: ObjectId, blockers: &[ObjectId]) {
    use engine::game::combat::AttackTarget;
    combat_drive(r, |r| {
        matches!(r.state().waiting_for, WaitingFor::DeclareAttackers { .. })
    });
    r.act(GameAction::DeclareAttackers {
        attacks: vec![(attacker, AttackTarget::Player(P1))],
        bands: vec![],
    })
    .expect("declare attackers");
    combat_drive(r, |r| {
        matches!(r.state().waiting_for, WaitingFor::DeclareBlockers { .. })
    });
    r.act(GameAction::DeclareBlockers {
        assignments: blockers.iter().map(|b| (*b, attacker)).collect(),
    })
    .expect("declare blockers");
    combat_drive(r, |r| {
        r.state().phase == Phase::DeclareBlockers
            && r.state().stack.is_empty()
            && matches!(r.state().waiting_for, WaitingFor::Priority { .. })
    });
}

fn life(state: &GameState, player: PlayerId) -> i32 {
    state.players[player.0 as usize].life
}

/// Atacante com vínculo vital equipado: se o dano do gatilho sai do atacante,
/// o controlador ganha vida; se saísse do equipamento, não.
fn equipped_board(
    equipment: (&str, &str),
    blockers: usize,
) -> (GameRunner, ObjectId, Vec<ObjectId>, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    library(&mut s);
    let attacker = s
        .add_creature(P0, "Lifelink Knight", 2, 2)
        .with_keyword(engine::types::keywords::Keyword::Lifelink)
        .id();
    let gear = s
        .add_artifact_from_oracle(P0, equipment.0, equipment.1)
        .with_subtypes(vec!["Equipment"])
        .id();
    let walls: Vec<ObjectId> = (0..blockers)
        .map(|i| s.add_creature(P1, &format!("Wall {i}"), 0, 2).id())
        .collect();
    let bystander = s.add_creature(P1, "Bystander", 1, 1).id();
    let mut runner = s.build();
    attach_to(&mut runner, gear, attacker);
    (runner, attacker, walls, bystander)
}

#[test]
fn tormentors_helm_blocked_attacker_deals_one_to_defending_player() {
    let (mut r, attacker, walls, _) = equipped_board(("Tormentor's Helm", TORMENTORS_HELM), 1);
    attack_and_block(&mut r, attacker, &walls);
    assert_eq!(life(r.state(), P1), 19, "1 damage to the defending player");
    assert_eq!(life(r.state(), P0), 21, "dealt by the lifelinked attacker");
}

#[test]
fn tormentors_helm_unblocked_attacker_does_not_trigger() {
    let (mut r, attacker, _, _) = equipped_board(("Tormentor's Helm", TORMENTORS_HELM), 1);
    attack_and_block(&mut r, attacker, &[]);
    assert_eq!(life(r.state(), P1), 20);
    assert_eq!(life(r.state(), P0), 20);
}

fn on_bf(state: &GameState, id: ObjectId) -> bool {
    state.battlefield.contains(&id)
}

#[test]
fn trailblazers_torch_deals_two_to_each_blocker_only() {
    let (mut r, attacker, walls, bystander) =
        equipped_board(("Trailblazer's Torch", TRAILBLAZERS_TORCH), 2);
    attack_and_block(&mut r, attacker, &walls);
    for wall in &walls {
        assert!(!on_bf(r.state(), *wall), "each blocker took 2 and died");
    }
    assert!(
        on_bf(r.state(), bystander),
        "a creature not blocking is untouched"
    );
    assert_eq!(
        life(r.state(), P0),
        24,
        "2 + 2, dealt by the lifelinked attacker"
    );
    assert_eq!(life(r.state(), P1), 20);
}

#[test]
fn trailblazers_torch_unblocked_deals_nothing() {
    let (mut r, attacker, _, bystander) =
        equipped_board(("Trailblazer's Torch", TRAILBLAZERS_TORCH), 0);
    attack_and_block(&mut r, attacker, &[]);
    assert!(on_bf(r.state(), bystander));
    assert_eq!(life(r.state(), P0), 20);
}

#[test]
fn simian_sling_blocked_itself_deals_one_to_defending_player() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    library(&mut s);
    let sling = s
        .add_creature_from_oracle(P0, "Simian Sling", 1, 1, SIMIAN_SLING)
        .as_artifact_creature()
        .with_subtypes(vec!["Equipment", "Monkey"])
        .id();
    let wall = s.add_creature(P1, "Wall", 0, 4).id();
    let mut r = s.build();
    attack_and_block(&mut r, sling, &[wall]);
    assert_eq!(life(r.state(), P1), 19);
}

#[test]
fn simian_sling_equipped_creature_blocked_deals_one() {
    let (mut r, attacker, walls, _) = equipped_board(("Simian Sling", SIMIAN_SLING), 1);
    attack_and_block(&mut r, attacker, &walls);
    assert_eq!(life(r.state(), P1), 19);
    assert_eq!(life(r.state(), P0), 21, "the equipped attacker deals it");
}
