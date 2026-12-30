//! Cartas da fila de cobertura do motor (rodada das 16h UTC de 18/12/2026).
//! A triagem mediu estas cartas no motor publicado e elas já jogam sem
//! lacuna; cada uma ganha aqui um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use std::sync::Arc;

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn gaps_with_subtypes(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        additional_cost: parsed.additional_cost,
        casting_restrictions: parsed.casting_restrictions,
        casting_options: parsed.casting_options,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
}

/// Responde às perguntas até a pilha esvaziar. `pick` escolhe entre as ações
/// legais de quem decide; `None` = a primeira legal.
fn drive(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameState, Option<PlayerId>, &[GameAction]) -> Option<GameAction>,
) {
    for _ in 0..80 {
        let st = runner.state();
        if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            if st.stack.is_empty() {
                return;
            }
            runner.act(GameAction::PassPriority).expect("passa");
            continue;
        }
        let who = st.waiting_for.acting_player();
        let actions = engine::ai_support::legal_actions(st);
        let action = pick(st, who, &actions)
            .or_else(|| actions.first().cloned())
            .expect("uma ação legal");
        runner.act(action).expect("ação aceita");
    }
    panic!("a pilha não esvaziou");
}

fn accept(actions: &[GameAction], yes: bool) -> Option<GameAction> {
    actions
        .iter()
        .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept, .. } if *accept == yes))
        .cloned()
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn pass_to_blockers(runner: &mut GameRunner) {
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("passa até os bloqueios");
    }
}

/// Faz de `equipment` um Equipamento preso em `host`.
fn attach_equipment(runner: &mut GameRunner, equipment: ObjectId, host: ObjectId) {
    {
        let obj = runner.state_mut().objects.get_mut(&equipment).unwrap();
        obj.card_types.core_types = vec![CoreType::Artifact];
        obj.card_types.subtypes = vec!["Equipment".to_string()];
        obj.base_card_types = obj.card_types.clone();
        obj.attached_to = Some(AttachTarget::Object(host));
    }
    if let Some(h) = runner.state_mut().objects.get_mut(&host) {
        if !h.attachments.contains(&equipment) {
            h.attachments.push(equipment);
        }
    }
    evaluate_layers(runner.state_mut());
}

// ---------------------------------------------------------------------------
// Jasmine Boreal of the Seven — "Creatures you control with no abilities
// can't be blocked by creatures with abilities."
// ---------------------------------------------------------------------------

const JASMINE: &str = "{T}: Add {G}{W}. Spend this mana only to cast creature spells with no abilities.\nCreatures you control with no abilities can't be blocked by creatures with abilities.";

#[test]
fn jasmine_boreal_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Jasmine Boreal of the Seven",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Druid"],
        JASMINE,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 (com Jasmine) ataca com uma 2/2; `attacker_vigilant` = a atacante tem
/// vigilância (uma habilidade). P1 bloqueia com uma criatura que voa ou com
/// uma vanilla. Devolve se o bloqueio foi aceito.
fn jasmine_block(attacker_vigilant: bool, blocker_flies: bool) -> bool {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Jasmine Boreal of the Seven", 2, 4, JASMINE);
    let attacker = {
        let mut b = s.add_creature(P0, "Atacante", 2, 2);
        if attacker_vigilant {
            b.vigilance();
        }
        b.id()
    };
    let blocker = {
        let mut b = s.add_creature(P1, "Bloqueadora", 1, 1);
        if blocker_flies {
            b.flying();
        }
        b.id()
    };
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataca");
    pass_to_blockers(&mut runner);
    runner.declare_blockers(&[(blocker, attacker)]).is_ok()
}

#[test]
fn jasmine_boreal_creature_without_abilities_evades_creature_with_abilities() {
    assert!(
        !jasmine_block(false, true),
        "a voadora não bloqueia a atacante sem habilidades"
    );
}

/// Controles: a bloqueadora sem habilidade bloqueia; a atacante COM habilidade
/// pode ser bloqueada pela voadora.
#[test]
fn jasmine_boreal_controls() {
    assert!(jasmine_block(false, false), "vanilla bloqueia vanilla");
    assert!(
        jasmine_block(true, true),
        "atacante com vigilância não é protegida"
    );
}

// ---------------------------------------------------------------------------
// Asmoranomardicadaistinaculdacar — "Sacrifice two Foods: Target creature
// deals 6 damage to itself."
// ---------------------------------------------------------------------------

const ASMORA: &str = "As long as you've discarded a card this turn, you may pay {B/R} to cast this spell.\nWhen Asmoranomardicadaistinaculdacar enters, you may search your library for a card named The Underworld Cookbook, reveal it, put it into your hand, then shuffle.\nSacrifice two Foods: Target creature deals 6 damage to itself.";

#[test]
fn asmoranomardicadaistinaculdacar_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Asmoranomardicadaistinaculdacar",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Wizard"],
        ASMORA,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 tem Asmora e `foods` Comidas; P1 tem uma 5/5. Devolve (zona da 5/5,
/// Comidas que sobraram no campo, a ativação foi aceita).
/// Anuncia a ativação numa cópia do jogo: só diz se o motor a aceita.
trait ProbeActivation {
    fn apply_probe_activation(self, source: ObjectId, index: usize) -> bool;
}

impl ProbeActivation for GameState {
    fn apply_probe_activation(self, source: ObjectId, index: usize) -> bool {
        let mut probe = GameRunner::from_state(self);
        probe
            .act(GameAction::ActivateAbility {
                source_id: source,
                ability_index: index,
                payment_mode: Default::default(),
            })
            .is_ok()
    }
}

fn asmora(foods: usize) -> (Zone, usize, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let asmora = s
        .add_creature_from_oracle(P0, "Asmoranomardicadaistinaculdacar", 3, 3, ASMORA)
        .id();
    let food_ids: Vec<ObjectId> = (0..foods)
        .map(|_| {
            s.add_artifact_from_oracle(
                P0,
                "Food",
                "{2}, {T}, Sacrifice this artifact: You gain 3 life.",
            )
            .with_subtypes(vec!["Food"])
            .id()
        })
        .collect();
    let victim = s.add_creature(P1, "Grandona", 5, 5).id();
    let mut runner = s.build();
    let index = runner.state().objects[&asmora]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("Damage"))
        .expect("a habilidade de dano");
    // O motor recusa já no anúncio quando o custo não pode ser pago.
    let payable = runner.state().clone().apply_probe_activation(asmora, index);
    let ok = payable
        && runner
            .activate(asmora, index)
            .target_object(victim)
            .pay_with(&food_ids)
            .try_resolve()
            .is_ok();
    drive(&mut runner, |_, _, _| None);
    let left = food_ids
        .iter()
        .filter(|f| zone_of(&runner, **f) == Zone::Battlefield)
        .count();
    (zone_of(&runner, victim), left, ok)
}

#[test]
fn asmoranomardicadaistinaculdacar_two_foods_make_the_creature_kill_itself() {
    let (victim, left, ok) = asmora(2);
    assert!(ok, "ativação aceita");
    assert_eq!(left, 0, "as duas Comidas foram sacrificadas");
    assert_eq!(victim, Zone::Graveyard, "6 de dano numa 5/5");
}

/// Controle: com uma Comida só, a habilidade não sai e a 5/5 fica.
#[test]
fn asmoranomardicadaistinaculdacar_one_food_is_not_enough() {
    let (victim, left, ok) = asmora(1);
    assert!(!ok, "uma Comida não paga o custo");
    assert_eq!(left, 1);
    assert_eq!(victim, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Nazahn, Revered Bladesmith — "Whenever an equipped creature you control
// attacks, you may tap target creature defending player controls."
// ---------------------------------------------------------------------------

const NAZAHN: &str = "When Nazahn enters, search your library for an Equipment card and reveal it. If you reveal a card named Hammer of Nazahn this way, put it onto the battlefield. Otherwise, put that card into your hand. Then shuffle.\nWhenever an equipped creature you control attacks, you may tap target creature defending player controls.";

#[test]
fn nazahn_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Nazahn, Revered Bladesmith",
        &[],
        &["Legendary", "Creature"],
        &["Cat", "Artificer"],
        NAZAHN,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 ataca com uma 2/2, equipada ou não; P1 tem uma 3/3 desvirada. Devolve
/// se a 3/3 de P1 ficou virada.
fn nazahn_taps(equipped: bool) -> bool {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Nazahn, Revered Bladesmith", 5, 4, NAZAHN);
    let attacker = s.add_creature(P0, "Atacante", 2, 2).id();
    let gear = s.add_artifact_from_oracle(P0, "Espada", "Equip {2}").id();
    let defender = s.add_creature(P1, "Defensora", 3, 3).id();
    let mut runner = s.build();
    if equipped {
        attach_equipment(&mut runner, gear, attacker);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataca");
    drive(&mut runner, |_, _, actions| {
        accept(actions, true).or_else(|| {
            actions
                .iter()
                .find(|a| format!("{a:?}").contains(&format!("{defender:?}")))
                .cloned()
        })
    });
    runner.state().objects[&defender].tapped
}

#[test]
fn nazahn_equipped_attacker_taps_a_defending_creature() {
    assert!(nazahn_taps(true));
}

/// Controle: criatura sem Equipamento ataca e nada vira.
#[test]
fn nazahn_unequipped_attacker_does_not_trigger() {
    assert!(!nazahn_taps(false));
}

// ---------------------------------------------------------------------------
// Gideon's Intervention — "As this enchantment enters, choose a card name.
// Your opponents can't cast spells with the chosen name."
// ---------------------------------------------------------------------------

const GIDEONS_INTERVENTION: &str = "As this enchantment enters, choose a card name.\nYour opponents can't cast spells with the chosen name.\nPrevent all damage that would be dealt to you and permanents you control by sources with the chosen name.";

#[test]
fn gideons_intervention_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Gideon's Intervention",
        &[],
        &["Enchantment"],
        &[],
        GIDEONS_INTERVENTION,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 conjura a Intervention nomeando `named`. Depois P0 conjura uma
/// instantânea qualquer e passa; com a prioridade, P1 tenta o Choque.
/// Devolve se o Choque de P1 está entre as ações legais.
fn intervention_lets_shock(named: &str) -> bool {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let gideon = s
        .add_enchantment_to_hand_from_oracle(P0, "Gideon's Intervention", GIDEONS_INTERVENTION)
        .with_mana_cost(free())
        .id();
    let filler = s
        .add_spell_to_hand_from_oracle(P0, "Pausa", true, "You gain 1 life.")
        .with_mana_cost(free())
        .id();
    let shock = s
        .add_spell_to_hand_from_oracle(P1, "Shock", true, "Shock deals 2 damage to any target.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, gideon), "conjura a Intervention");
    runner.advance_until_stack_empty();
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::NamedChoice { .. }),
        "pergunta o nome: {}",
        runner.waiting_for_kind()
    );
    runner.state_mut().all_card_names = Arc::from(["Shock".to_string(), "Other".to_string()]);
    runner
        .act(GameAction::ChooseOption {
            choice: named.to_string(),
        })
        .expect("escolhe o nome");
    runner.advance_until_stack_empty();
    assert_eq!(zone_of(&runner, gideon), Zone::Battlefield);
    assert!(try_cast(&mut runner, filler), "conjura a instantânea");
    runner.act(GameAction::PassPriority).expect("P0 passa");
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1),
        "P1 com a prioridade: {}",
        runner.waiting_for_kind()
    );
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == shock))
}

#[test]
fn gideons_intervention_stops_the_named_spell() {
    assert!(!intervention_lets_shock("Shock"));
}

/// Controle: outro nome, o Choque sai.
#[test]
fn gideons_intervention_other_name_does_not_stop_it() {
    assert!(intervention_lets_shock("Other"));
}

// ---------------------------------------------------------------------------
// Võx, Child of the Collective — "the next artifact creature spell and the
// next Spacecraft spell you cast this turn have undaunted."
// ---------------------------------------------------------------------------

const VOX: &str = "When Võx enters and at the beginning of your first main phase, the next artifact creature spell and the next Spacecraft spell you cast this turn have undaunted. (They cost {1} less to cast for each opponent.)";

#[test]
fn vox_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Võx, Child of the Collective",
        &[],
        &["Legendary", "Artifact", "Creature"],
        &["Phyrexian", "Construct"],
        VOX,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

fn generic(n: u32) -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: n,
    }
}

/// P0 conjura Võx (grátis) com 2 terrenos no campo e depois tenta, nesta
/// ordem, as cartas de `spells` (nome, é artefato-criatura, subtipo), todas
/// de custo {3}. Devolve quais saíram.
fn vox_then(cast_vox: bool, spells: &[(&str, bool, Option<&str>)]) -> Vec<bool> {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let vox = s
        .add_creature_to_hand_from_oracle(P0, "Võx, Child of the Collective", 2, 2, VOX)
        .with_mana_cost(free())
        .id();
    for _ in 0..2 {
        s.add_basic_land(P0, engine::types::mana::ManaColor::Green);
    }
    let ids: Vec<ObjectId> = spells
        .iter()
        .map(|(name, artifact, sub)| {
            let mut b = s.add_creature_to_hand(P0, name, 1, 1);
            b.with_mana_cost(generic(3));
            if *artifact {
                b.as_artifact_creature();
            }
            if let Some(sub) = sub {
                b.with_subtypes(vec![sub]);
            }
            b.id()
        })
        .collect();
    let mut runner = s.build();
    if cast_vox {
        assert!(try_cast(&mut runner, vox), "conjura Võx");
        drive(&mut runner, |_, _, _| None);
    }
    ids.into_iter()
        .map(|id| {
            let ok = try_cast(&mut runner, id);
            drive(&mut runner, |_, _, _| None);
            ok && zone_of(&runner, id) == Zone::Battlefield
        })
        .collect()
}

#[test]
fn vox_artifact_creature_spell_has_undaunted() {
    // {3} com um oponente custa {2}: cabe nos dois terrenos.
    assert_eq!(vox_then(true, &[("Robô", true, None)]), vec![true]);
}

#[test]
fn vox_spacecraft_spell_has_undaunted() {
    assert_eq!(
        vox_then(true, &[("Nave", false, Some("Spacecraft"))]),
        vec![true]
    );
}

/// Controles: sem Võx a artefato-criatura custa {3}; com Võx a criatura que
/// não é artefato nem Spacecraft também custa {3}.
#[test]
fn vox_controls() {
    assert_eq!(vox_then(false, &[("Robô", true, None)]), vec![false]);
    assert_eq!(vox_then(true, &[("Urso", false, None)]), vec![false]);
}

// ---------------------------------------------------------------------------
// Plasm Capture — "Counter target spell. At the beginning of your next first
// main phase, add X mana in any combination of colors, where X is that
// spell's mana value."
// ---------------------------------------------------------------------------

const PLASM_CAPTURE: &str = "Counter target spell. At the beginning of your next first main phase, add X mana in any combination of colors, where X is that spell's mana value.";

#[test]
fn plasm_capture_has_no_gap() {
    let gaps = gaps_with_subtypes("Plasm Capture", &[], &["Instant"], &[], PLASM_CAPTURE);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 conjura uma criatura de custo {`mv`} (paga com terrenos) e, com ela na
/// pilha, a Plasm Capture (grátis) mirando-a. Devolve (zona da criatura, mana
/// na reserva de P0 depois do gatilho do próximo primeiro principal, mana
/// antes do fim do turno da conjuração).
fn plasm_capture(mv: u32) -> (Zone, usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for _ in 0..mv {
        s.add_basic_land(P0, engine::types::mana::ManaColor::Green);
    }
    let creature = s
        .add_creature_to_hand(P0, "Alvo", 2, 2)
        .with_mana_cost(generic(mv))
        .id();
    for p in [P0, P1] {
        s.with_library_top(p, &["Compra 1", "Compra 2", "Compra 3"]);
    }
    let plasm = s
        .add_spell_to_hand_from_oracle(P0, "Plasm Capture", true, PLASM_CAPTURE)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, creature), "conjura a criatura");
    let card_id = runner.state().objects[&plasm].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: plasm,
            card_id,
            targets: vec![creature],
            payment_mode: Default::default(),
        })
        .or_else(|_| runner.choose_first_legal_target())
        .expect("conjura a Plasm Capture");
    drive(&mut runner, |_, _, _| None);
    let zone = zone_of(&runner, creature);
    let now = runner.state().players[0].mana_pool.total();
    let start = runner.state().turn_number;
    for _ in 0..400 {
        let st = runner.state();
        let in_target_main =
            st.turn_number > start && st.active_player == P0 && st.phase == Phase::PreCombatMain;
        if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            if in_target_main && st.stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("passa");
            continue;
        }
        let actions = engine::ai_support::legal_actions(st);
        let action = actions
            .first()
            .cloned()
            .unwrap_or_else(|| panic!("sem ação legal em {:?}", st.waiting_for));
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    assert!(
        st.turn_number > start && st.active_player == P0 && st.phase == Phase::PreCombatMain,
        "chegou ao primeiro principal seguinte de P0"
    );
    (zone, st.players[0].mana_pool.total(), now)
}

#[test]
fn plasm_capture_adds_mana_equal_to_the_countered_spells_value_next_main() {
    let (zone, later, now) = plasm_capture(3);
    assert_eq!(zone, Zone::Graveyard, "a criatura foi anulada");
    assert_eq!(now, 0, "nada na hora");
    assert_eq!(later, 3, "três manas no próximo primeiro principal");
}

/// Controle: mágica de valor 1 devolve 1.
#[test]
fn plasm_capture_tracks_the_countered_spells_value() {
    let (zone, later, _) = plasm_capture(1);
    assert_eq!(zone, Zone::Graveyard);
    assert_eq!(later, 1);
}

// ---------------------------------------------------------------------------
// Izzet Generatorium — "If you would get one or more {E} (energy counters),
// you get that many plus one {E} instead."
// ---------------------------------------------------------------------------

const GENERATORIUM: &str = "If you would get one or more {E} (energy counters), you get that many plus one {E} instead.\n{T}: Draw a card. Activate only if you've paid or lost four or more {E} this turn.";

#[test]
fn izzet_generatorium_has_no_gap() {
    let gaps = gaps_with_subtypes("Izzet Generatorium", &[], &["Artifact"], &[], GENERATORIUM);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 (com ou sem o Generatorium) conjura uma mágica com `oracle` mirando P0
/// quando ela pede alvo. Devolve (energia de P0, veneno de P0).
fn generatorium(with: bool, oracle: &str) -> (u32, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    if with {
        s.add_artifact_from_oracle(P0, "Izzet Generatorium", GENERATORIUM);
    }
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Faisca", false, oracle)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(
        try_cast(&mut runner, spell) || runner.cast(spell).target_player(P0).try_resolve().is_ok()
    );
    drive(&mut runner, |_, _, actions| {
        actions
            .iter()
            .find(|a| format!("{a:?}").contains("Player(PlayerId(0))"))
            .cloned()
    });
    let p = &runner.state().players[0];
    (p.energy, p.poison_counters)
}

#[test]
fn izzet_generatorium_adds_one_energy() {
    assert_eq!(generatorium(true, "You get {E}{E}.").0, 3);
}

/// Controles: sem o Generatorium são 2; veneno não é energia e não cresce.
#[test]
fn izzet_generatorium_controls() {
    assert_eq!(generatorium(false, "You get {E}{E}.").0, 2);
    assert_eq!(
        generatorium(true, "Target player gets two poison counters.").1,
        2
    );
}

// ---------------------------------------------------------------------------
// Mjölnir, Storm Hammer — "Whenever equipped creature attacks, tap target
// creature defending player controls and put a stun counter on it. Then
// Mjölnir deals damage to each opponent equal to the number of tapped
// creatures that opponent controls."
// ---------------------------------------------------------------------------

const MJOLNIR: &str = "When Mjölnir enters, attach it to target legendary creature you control.\nWhenever equipped creature attacks, tap target creature defending player controls and put a stun counter on it. Then Mjölnir deals damage to each opponent equal to the number of tapped creatures that opponent controls.\nEquip {4}";

#[test]
fn mjolnir_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Mjölnir, Storm Hammer",
        &["Equip"],
        &["Legendary", "Artifact"],
        &["Equipment"],
        MJOLNIR,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 ataca com uma 3/3 (equipada ou não). P1 tem duas criaturas
/// desviradas e uma virada. Devolve (vida de P1 depois do gatilho, a mirada
/// ficou virada, marcadores de atordoamento nela).
fn mjolnir(equipped: bool) -> (i32, bool, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let attacker = s.add_creature(P0, "Thor", 3, 3).id();
    let hammer = s
        .add_artifact_from_oracle(P0, "Mjölnir, Storm Hammer", MJOLNIR)
        .id();
    let target = s.add_creature(P1, "Alvo", 2, 2).id();
    s.add_creature(P1, "Outra", 2, 2);
    let already = s.add_creature(P1, "Virada", 2, 2).id();
    let mut runner = s.build();
    runner.state_mut().objects.get_mut(&already).unwrap().tapped = true;
    if equipped {
        attach_equipment(&mut runner, hammer, attacker);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataca");
    drive(&mut runner, |_, _, actions| {
        actions
            .iter()
            .find(|a| format!("{a:?}").contains(&format!("{target:?}")))
            .cloned()
    });
    let obj = &runner.state().objects[&target];
    let stun = obj
        .counters
        .iter()
        .filter(|(k, _)| format!("{k:?}").contains("Stun"))
        .map(|(_, n)| *n)
        .sum();
    (runner.life(P1), obj.tapped, stun)
}

#[test]
fn mjolnir_taps_stuns_and_deals_damage_per_tapped_creature() {
    // A mirada vira (2 viradas agora): 2 de dano.
    assert_eq!(mjolnir(true), (18, true, 1));
}

/// Controle: sem o martelo, nada acontece no ataque.
#[test]
fn mjolnir_unequipped_attacker_does_nothing() {
    assert_eq!(mjolnir(false), (20, false, 0));
}

// ---------------------------------------------------------------------------
// Psionic Ritual — "Exile target instant or sorcery card from a graveyard and
// copy it. You may cast the copy without paying its mana cost. Exile Psionic
// Ritual."
// ---------------------------------------------------------------------------

const PSIONIC_RITUAL: &str = "Replicate—Tap an untapped Horror you control. (When you cast this spell, copy it for each time you paid its replicate cost. You may choose new targets for the copies.)\nExile target instant or sorcery card from a graveyard and copy it. You may cast the copy without paying its mana cost.\nExile Psionic Ritual.";

#[test]
fn psionic_ritual_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Psionic Ritual",
        &["Replicate"],
        &["Sorcery"],
        &[],
        PSIONIC_RITUAL,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 conjura o Ritual mirando um feitiço "ganhe 5 de vida" no cemitério de
/// P1; `cast_copy` = aceita conjurar a cópia. Devolve (vida de P0, zona do
/// feitiço de P1, zona do Ritual).
fn psionic_ritual(cast_copy: bool) -> (i32, Zone, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let ritual = s
        .add_spell_to_hand_from_oracle(P0, "Psionic Ritual", false, PSIONIC_RITUAL)
        .with_mana_cost(free())
        .id();
    let gift = s
        .add_spell_to_graveyard(P1, "Presente", false)
        .from_oracle_text("You gain 5 life.")
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, ritual), "conjura o Ritual");
    // "You may cast the copy" chega como escolha de cartas: nenhuma = recusa.
    drive(&mut runner, |_, _, actions| {
        accept(actions, cast_copy).or_else(|| {
            actions
                .iter()
                .find(|a| match a {
                    GameAction::SelectCards { cards } => cards.is_empty() != cast_copy,
                    _ => false,
                })
                .cloned()
        })
    });
    (
        runner.life(P0),
        zone_of(&runner, gift),
        zone_of(&runner, ritual),
    )
}

#[test]
fn psionic_ritual_casts_a_copy_of_the_exiled_spell() {
    assert_eq!(psionic_ritual(true), (25, Zone::Exile, Zone::Exile));
}

/// Controle: recusando a cópia, ninguém ganha vida; o feitiço sai do
/// cemitério de todo jeito.
#[test]
fn psionic_ritual_declining_the_copy() {
    assert_eq!(psionic_ritual(false), (20, Zone::Exile, Zone::Exile));
}

// ---------------------------------------------------------------------------
// Teferi, Who Slows the Sunset — "+1: Choose up to one target artifact, up to
// one target creature, and up to one target land. Untap the chosen
// permanents you control. Tap the chosen permanents you don't control. You
// gain 2 life."
// ---------------------------------------------------------------------------

const TEFERI_SUNSET: &str = "+1: Choose up to one target artifact, up to one target creature, and up to one target land. Untap the chosen permanents you control. Tap the chosen permanents you don't control. You gain 2 life.\n−2: Look at the top three cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order.\n−7: You get an emblem with \"Untap all permanents you control during each opponent's untap step\" and \"You draw a card during each opponent's draw step.\"";

#[test]
fn teferi_who_slows_the_sunset_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Teferi, Who Slows the Sunset",
        &[],
        &["Legendary", "Planeswalker"],
        &["Teferi"],
        TEFERI_SUNSET,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// +1 mirando a criatura VIRADA de P0 e o terreno DESVIRADO de P1. Devolve
/// (criatura de P0 virada, terreno de P1 virado, vida de P0, terreno de P0
/// virado — fora dos alvos).
fn teferi_plus_one() -> (bool, bool, i32, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let teferi = s
        .add_planeswalker_from_oracle(
            P0,
            "Teferi, Who Slows the Sunset",
            "Teferi",
            3,
            TEFERI_SUNSET,
        )
        .id();
    let mine = s.add_creature(P0, "Minha", 2, 2).id();
    let my_land = s.add_basic_land(P0, engine::types::mana::ManaColor::White);
    let their_land = s.add_basic_land(P1, engine::types::mana::ManaColor::Red);
    let mut runner = s.build();
    for id in [mine, my_land] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    runner
        .activate(teferi, 0)
        .target_objects(&[mine, their_land])
        .resolve();
    drive(&mut runner, |_, _, _| None);
    let st = runner.state();
    (
        st.objects[&mine].tapped,
        st.objects[&their_land].tapped,
        runner.life(P0),
        st.objects[&my_land].tapped,
    )
}

#[test]
fn teferi_plus_one_untaps_mine_taps_theirs_and_gains_two() {
    let (mine, theirs, life, _) = teferi_plus_one();
    assert!(!mine, "a minha criatura desvira");
    assert!(theirs, "o terreno do oponente vira");
    assert_eq!(life, 22);
}

/// Controle: o meu terreno virado, que não foi escolhido, segue virado.
#[test]
fn teferi_plus_one_leaves_unchosen_permanents_alone() {
    let (_, _, _, my_land) = teferi_plus_one();
    assert!(my_land);
}
