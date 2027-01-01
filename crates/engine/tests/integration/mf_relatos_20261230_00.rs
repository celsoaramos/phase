//! Relatos da mesa de 29/12/2026 (rodada das 00h UTC de 30/12).

use engine::ai_support::legal_actions;
use engine::game::effects::attach::attach_to;
use engine::game::game_object::{PhaseOutCause, PhaseStatus};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const KRENKO: &str =
    "{T}: Create X 1/1 red Goblin creature tokens, where X is the number of Goblins you control.";
const MIRROR_SHIELD: &str = "Equipped creature gets +0/+2 and has hexproof and \"Whenever a creature with deathtouch blocks or becomes blocked by this creature, destroy that creature.\"\nEquip {2} ({2}: Attach to target creature you control. Equip only as a sorcery.)";
const RAVENOUS_SLIME: &str = "This creature can't be blocked by creatures with power 2 or less.\nIf a creature an opponent controls would die, instead exile it and put a number of +1/+1 counters equal to that creature's power on this creature.";

fn activate(source: ObjectId) -> GameAction {
    GameAction::ActivateAbility {
        source_id: source,
        ability_index: 0,
        payment_mode: CastPaymentMode::Auto,
    }
}

/// Relato a538ea6a (The Phasing of Zhalfir): Krenko fora de fase criava Goblins. Um permanente
/// fora de fase é tratado como se não existisse (CR 702.26b).
#[test]
fn a_phased_out_permanent_cannot_activate_its_abilities() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let krenko = scenario
        .add_creature_from_oracle(P0, "Krenko, Mob Boss", 3, 3, KRENKO)
        .with_subtypes(vec!["Goblin", "Warrior"])
        .id();
    let mut runner = scenario.build();
    let offered = |runner: &GameRunner| {
        legal_actions(runner.state()).iter().any(
            |action| matches!(action, GameAction::ActivateAbility { source_id, .. } if *source_id == krenko),
        )
    };
    assert!(offered(&runner), "in phase, Krenko can be activated");

    let object = runner.state_mut().objects.get_mut(&krenko).unwrap();
    object.phase_status = PhaseStatus::PhasedOut {
        cause: PhaseOutCause::Directly,
    };
    assert!(!offered(&runner));
    assert!(runner.act(activate(krenko)).is_err());
    assert!(!runner.state().objects[&krenko].tapped);

    let object = runner.state_mut().objects.get_mut(&krenko).unwrap();
    object.phase_status = PhaseStatus::PhasedIn;
    runner.act(activate(krenko)).expect("phased back in");
    runner.advance_until_stack_empty();
    assert_eq!(runner.battlefield_count(P0), 2);
}

/// Um combate de `attacker` (P0) contra `blocker` (P1), com o Mirror Shield em `shielded`.
/// Devolve as zonas (atacante, bloqueador) antes do dano de combate.
fn shield_combat(shield_on_attacker: bool, touch: [bool; 2]) -> (Zone, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut add = |player: PlayerId, name: &str, deathtouch: bool| {
        let mut card = scenario.add_creature(player, name, 1, 6);
        if deathtouch {
            card.deathtouch();
        }
        card.id()
    };
    let attacker = add(P0, "Attacker", touch[0]);
    let blocker = add(P1, "Blocker", touch[1]);
    let owner = if shield_on_attacker { P0 } else { P1 };
    let shield = scenario
        .add_artifact_from_oracle(owner, "Mirror Shield", MIRROR_SHIELD)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    let host = if shield_on_attacker {
        attacker
    } else {
        blocker
    };
    attach_to(runner.state_mut(), shield, host);
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(runner.state().objects[&host].has_keyword(&Keyword::Hexproof));

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, engine::game::combat::AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..4 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("to blocks");
    }
    runner
        .declare_blockers(&[(blocker, attacker)])
        .expect("block");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().phase, Phase::DeclareBlockers);
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    (zone(attacker), zone(blocker))
}

/// Relato d2648526: Champion of the Flame com Basilisk Collar (toque mortífero) e Mirror Shield
/// foi destruída ao ser bloqueada por uma criatura comum. O gatilho é sobre a OUTRA criatura.
#[test]
fn mirror_shield_destroys_only_the_deathtouch_partner() {
    let (field, grave) = (Zone::Battlefield, Zone::Graveyard);
    // O portador com toque mortífero, a outra sem: nada morre, atacando ou bloqueando.
    assert_eq!(shield_combat(true, [true, false]), (field, field));
    assert_eq!(shield_combat(false, [false, true]), (field, field));
    // A outra com toque mortífero: só ela é destruída.
    assert_eq!(shield_combat(true, [false, true]), (field, grave));
    assert_eq!(shield_combat(false, [true, false]), (grave, field));
    // As duas: só a outra.
    assert_eq!(shield_combat(true, [true, true]), (field, grave));
    // Nenhuma.
    assert_eq!(shield_combat(true, [false, false]), (field, field));
}

/// Relato 916b948f: a criatura do oponente ia para o exílio e o Ravenous Slime não crescia.
#[test]
fn ravenous_slime_grows_by_the_power_of_what_would_have_died() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let slime = scenario
        .add_creature_from_oracle(P0, "Ravenous Slime", 1, 1, RAVENOUS_SLIME)
        .id();
    // Poder 3 de base e um marcador: vale o poder que ela tinha em campo.
    let victim = scenario
        .add_creature(P1, "Goblin Wardriver", 3, 1)
        .with_plus_counters(1)
        .id();
    let mine = scenario.add_creature(P0, "Mine", 5, 1).id();
    let bolts = [scenario.add_bolt_to_hand(P0), scenario.add_bolt_to_hand(P0)];
    let mut runner = scenario.build();
    let counters = |runner: &GameRunner, id: ObjectId| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };

    runner.cast(bolts[0]).target_object(victim).resolve();
    assert_eq!(runner.state().objects[&victim].zone, Zone::Exile);
    assert_eq!(counters(&runner, slime), 4);
    assert_eq!(counters(&runner, victim), 0, "the exiled card gets none");

    // Criatura minha morre normalmente.
    runner.cast(bolts[1]).target_object(mine).resolve();
    assert_eq!(runner.state().objects[&mine].zone, Zone::Graveyard);
    assert_eq!(counters(&runner, slime), 4);
}

const FOUNDING: &str = "Read ahead (Choose a chapter and start with that many lore counters. Add one after your draw step. Skipped chapters don't trigger. Sacrifice after III.)\nI — You may cast an instant or sorcery spell with mana value 1 or 2 from your hand without paying its mana cost.\nII — Target player mills four cards.\nIII — Exile target instant or sorcery card from your graveyard. Copy it. You may cast the copy.";

/// Relato 81f1394a: o capítulo III sem carta no cemitério sai da pilha sem alvo (CR 603.3d) e a
/// saga é sacrificada antes de alguém ter prioridade (CR 714.4 + CR 704.3).
#[test]
fn a_final_chapter_with_no_target_still_sacrifices_the_saga() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 10]);
    }
    let saga = scenario
        .add_enchantment_from_oracle(P0, "Founding the Third Path", "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(FOUNDING)
        .id();
    scenario.with_counter(saga, CounterType::Lore, 2);
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.phase = Phase::Draw;
    state.active_player = P0;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    for _ in 0..4 {
        if runner.state().phase == Phase::PreCombatMain {
            break;
        }
        runner.act(GameAction::PassPriority).expect("to main");
    }
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
    assert_eq!(runner.state().objects[&saga].zone, Zone::Graveyard);
}

/// O mesmo ao entrar: Read ahead direto no capítulo III (reproduzido no motor publicado). Com
/// alvo, a saga espera o capítulo sair da pilha.
#[test]
fn a_saga_entering_at_its_final_chapter_waits_only_for_a_real_ability() {
    for with_target in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let saga = scenario
            .add_enchantment_to_hand_from_oracle(P0, "Founding the Third Path", "")
            .with_subtypes(vec!["Saga"])
            .from_oracle_text_with_keywords(&["Read Ahead"], FOUNDING)
            .id();
        if with_target {
            scenario.add_spell_to_graveyard(P0, "Old Bolt", true);
        }
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&saga].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: saga,
                card_id,
                targets: Vec::new(),
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast");
        for _ in 0..2 {
            runner.act(GameAction::PassPriority).expect("pass");
        }
        assert!(matches!(
            runner.state().waiting_for,
            WaitingFor::NamedChoice { .. }
        ));
        runner
            .act(GameAction::ChooseOption {
                choice: "3".to_string(),
            })
            .expect("chapter III");
        assert_eq!(runner.state().stack.len(), usize::from(with_target));
        let zone = runner.state().objects[&saga].zone;
        if with_target {
            assert_eq!(zone, Zone::Battlefield, "its ability is on the stack");
        } else {
            assert_eq!(zone, Zone::Graveyard);
        }
    }
}

const TAINTED_PACT: &str = "Exile the top card of your library. You may put that card into your hand unless it has the same name as another card exiled this way. Repeat this process until you put a card into your hand or you exile two cards with the same name, whichever comes first.";

/// Relato 33144502: Tainted Pact esvazia um grimório de cartas diferentes (o combo com a
/// Thassa's Oracle), pondo a última na mão.
#[test]
fn tainted_pact_exiles_a_whole_singleton_library() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..90).map(|n| format!("Card {n}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    scenario.with_library_top(P0, &names);
    let pact = scenario
        .add_spell_to_hand_from_oracle(P0, "Tainted Pact", true, TAINTED_PACT)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&pact].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: pact,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    for _ in 0..3 {
        runner.act(GameAction::PassPriority).expect("pass");
    }
    let mut asked = 0;
    while matches!(
        runner.state().waiting_for,
        WaitingFor::OptionalEffectChoice { .. }
    ) {
        asked += 1;
        let last = runner.state().players[0].library.is_empty();
        runner
            .act(GameAction::DecideOptionalEffect { accept: last })
            .expect("decide");
    }
    assert_eq!(asked, 90);
    assert!(runner.state().players[0].library.is_empty());
    assert_eq!(runner.state().players[0].hand.len(), 1);
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
}

/// Relato 42ef2ec8 ("terreno imbloqueável", contra o Mutavault do robô): animado e atacando, ele
/// é bloqueado como qualquer criatura. E o pagamento automático da animação virava o próprio
/// Mutavault com uma Planície livre, o que o tirava do combate.
#[test]
fn an_animated_mutavault_is_paid_by_another_land_and_can_be_blocked() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, engine::types::mana::ManaColor::White);
    let mutavault = scenario
        .add_land_from_oracle(P0, "Mutavault", "{T}: Add {C}.\n{1}: This land becomes a 2/2 creature with all creature types until end of turn. It's still a land.")
        .id();
    scenario.with_counter(mutavault, CounterType::Plus1Plus1, 1);
    let blocker = scenario.add_creature(P1, "Ichor Synthesizer", 1, 3).id();
    let mut runner = scenario.build();
    let animate = legal_actions(runner.state())
        .into_iter()
        .find(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == mutavault))
        .expect("animate");
    runner.act(animate).expect("activate");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&mutavault].power, Some(3));
    assert!(
        !runner.state().objects[&mutavault].tapped,
        "paid with the Plains"
    );
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(mutavault, engine::game::combat::AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..4 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("to blocks");
    }
    runner
        .declare_blockers(&[(blocker, mutavault)])
        .expect("the land is blocked");
}

/// 31/12/2026 ("o bot tapa o próprio Mutavault depois dele virar criatura"): já animado, ele
/// pagava o custo genérico da mágica seguinte com uma Planície livre, e virado não ataca nem
/// bloqueia. Só paga quando os outros terrenos não bastam.
#[test]
fn an_animated_mutavault_pays_for_other_spells_last() {
    let tapped_after_casting = |plains: usize| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        for _ in 0..plains {
            scenario.add_basic_land(P0, engine::types::mana::ManaColor::White);
        }
        let mutavault = scenario
            .add_land_from_oracle(P0, "Mutavault", "{T}: Add {C}.\n{1}: This land becomes a 2/2 creature with all creature types until end of turn. It's still a land.")
            .id();
        let spell = scenario
            .add_creature_to_hand(P0, "Construct", 2, 2)
            .with_mana_cost(engine::types::mana::ManaCost::generic(2))
            .id();
        let mut runner = scenario.build();
        let animate = legal_actions(runner.state())
            .into_iter()
            .find(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == mutavault))
            .expect("animate");
        runner.act(animate).expect("activate");
        runner.advance_until_stack_empty();
        assert!(!runner.state().objects[&mutavault].tapped);
        let card_id = runner.state().objects[&spell].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast for {2}");
        assert_eq!(runner.state().stack.len(), 1, "paid");
        runner.state().objects[&mutavault].tapped
    };
    assert!(!tapped_after_casting(3), "two Plains cover it");
    assert!(
        tapped_after_casting(2),
        "one Plains is left: the land has to pay"
    );
}
