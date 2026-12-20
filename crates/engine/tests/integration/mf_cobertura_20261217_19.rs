//! Cartas da fila de cobertura do motor (rodada O, 17/12/2026, sessão
//! manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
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
    let mut face_keywords: Vec<engine::types::keywords::Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<engine::types::keywords::Keyword>().ok())
        .filter(|k| !matches!(k, engine::types::keywords::Keyword::Unknown(_)))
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

fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..24 {
        let waiting = &runner.state().waiting_for;
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        // "Up to N" card choices: take as many as allowed.
        let widest = actions
            .iter()
            .filter_map(|a| match a {
                GameAction::SelectCards { cards } => Some((cards.len(), a.clone())),
                _ => None,
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, a)| a);
        let Some(action) = widest.or_else(|| actions.into_iter().next()) else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

fn hand_size(runner: &GameRunner, player: engine::types::player::PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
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

fn power_of(runner: &GameRunner, id: ObjectId) -> i32 {
    runner.state().objects[&id].power.unwrap_or_default()
}

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

// ---------------------------------------------------------------------------
// Daredevil Dragster — "At end of combat, if this Vehicle attacked or blocked
// this combat, put a velocity counter on it. Then if it has two or more
// velocity counters on it, sacrifice it and draw two cards." (CR 508.1 +
// CR 509.1 + CR 603.4)
// ---------------------------------------------------------------------------

const DRAGSTER: &str = "At end of combat, if this Vehicle attacked or blocked this combat, put a velocity counter on it. Then if it has two or more velocity counters on it, sacrifice it and draw two cards.\nCrew 2";

#[test]
fn daredevil_dragster_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Daredevil Dragster",
        &["Crew 2"],
        &["Artifact"],
        &["Vehicle"],
        DRAGSTER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Attacks,
    Blocks,
    StaysHome,
}

fn velocity() -> engine::types::counter::CounterType {
    engine::types::counter::CounterType::Generic("velocity".to_string())
}

/// The Dragster (animated, 4/4) with `before` velocity counters takes `role` in
/// combat. Returns (its zone, cards P0 drew, velocity counters after).
fn dragster(role: Role, before: u32) -> (Zone, usize, u32) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let dragster = scenario
        .add_creature_from_oracle(P0, "Daredevil Dragster", 4, 4, DRAGSTER)
        .with_subtypes(vec!["Vehicle"])
        .id();
    scenario.with_counter(dragster, velocity(), before);
    let mine = scenario.add_creature(P0, "Other Attacker", 1, 1).id();
    let theirs = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    scenario.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    let mut runner = scenario.build();
    let hand_before = hand_size(&runner, P0);
    if role == Role::Blocks {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
        runner.advance_to_combat();
        runner
            .declare_attackers(&[(theirs, AttackTarget::Player(P0))])
            .expect("the Bear attacks");
        for _ in 0..10 {
            if matches!(
                runner.state().waiting_for,
                WaitingFor::DeclareBlockers { .. }
            ) {
                break;
            }
            runner
                .act(GameAction::PassPriority)
                .expect("pass to blocks");
        }
        runner
            .declare_blockers(&[(dragster, theirs)])
            .expect("the Dragster blocks");
    } else {
        runner.advance_to_combat();
        let attacker = if role == Role::Attacks {
            dragster
        } else {
            mine
        };
        runner
            .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
            .expect("attack");
    }
    for _ in 0..60 {
        if runner.state().phase == Phase::PostCombatMain && runner.state().stack.is_empty() {
            break;
        }
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.first().cloned() else {
            break;
        };
        runner.act(action).expect("act");
    }
    assert_eq!(
        runner.state().phase,
        Phase::PostCombatMain,
        "reach guard: combat ended"
    );
    let obj = &runner.state().objects[&dragster];
    (
        obj.zone,
        hand_size(&runner, P0) - hand_before,
        obj.counters.get(&velocity()).copied().unwrap_or(0),
    )
}

/// CR 508.1: attacked — first velocity counter, it stays.
#[test]
fn daredevil_dragster_gets_a_counter_after_attacking() {
    assert_eq!(dragster(Role::Attacks, 0), (Zone::Battlefield, 0, 1));
}

/// Second counter: sacrificed and two cards drawn.
#[test]
fn daredevil_dragster_cashes_in_on_the_second_counter() {
    assert_eq!(dragster(Role::Attacks, 1).0, Zone::Graveyard);
    assert_eq!(dragster(Role::Attacks, 1).1, 2);
}

/// CR 509.1: blocking counts too.
#[test]
fn daredevil_dragster_gets_a_counter_after_blocking() {
    assert_eq!(dragster(Role::Blocks, 0), (Zone::Battlefield, 0, 1));
}

/// Control: it stayed out of combat — no counter.
#[test]
fn daredevil_dragster_out_of_combat_gets_nothing() {
    assert_eq!(dragster(Role::StaysHome, 0), (Zone::Battlefield, 0, 0));
}

// ---------------------------------------------------------------------------
// Floodgate — "When this creature has flying, sacrifice it." (CR 603.8 state
// trigger on the source's own keyword)
// ---------------------------------------------------------------------------

const FLOODGATE: &str = "Defender\nWhen this creature has flying, sacrifice it.\nWhen this creature leaves the battlefield, it deals damage to each nonblue creature without flying equal to half the number of Islands you control, rounded down.";

const GIVE_FLYING: &str = "Target creature gains flying until end of turn.";
const GIVE_TRAMPLE: &str = "Target creature gains trample until end of turn.";

#[test]
fn floodgate_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Floodgate",
        &["Defender"],
        &["Creature"],
        &["Wall"],
        FLOODGATE,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Floodgate gets the keyword `spell_text` grants. Returns its zone.
fn floodgate_after(spell_text: &str) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let gate = scenario
        .add_creature_from_oracle(P0, "Floodgate", 0, 5, FLOODGATE)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Grant", true, spell_text)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_object(gate).resolve();
    answer_prompts(&mut runner);
    runner.state().objects[&gate].zone
}

/// CR 603.8: gaining flying makes it sacrifice itself.
#[test]
fn floodgate_sacrifices_itself_when_it_gains_flying() {
    assert_eq!(floodgate_after(GIVE_FLYING), Zone::Graveyard);
}

/// Control: another keyword leaves it alone.
#[test]
fn floodgate_stays_with_another_keyword() {
    assert_eq!(floodgate_after(GIVE_TRAMPLE), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Legion's Initiative — "{R}{W}, Exile this enchantment: Exile all creatures
// you control. At the beginning of the next combat, return those cards to the
// battlefield under their owner's control and those creatures gain haste until
// end of turn." (CR 603.7a delayed trigger + CR 507.1)
// ---------------------------------------------------------------------------

const LEGIONS_INITIATIVE: &str = "Red creatures you control get +1/+0.\nWhite creatures you control get +0/+1.\n{R}{W}, Exile this enchantment: Exile all creatures you control. At the beginning of the next combat, return those cards to the battlefield under their owner's control and those creatures gain haste until end of turn.";

#[test]
fn legions_initiative_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Legion's Initiative",
        &[],
        &["Enchantment"],
        &[],
        LEGIONS_INITIATIVE,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Activate the exile; returns (bear zone right after, bear zone and haste at
/// the beginning of combat).
fn legions_initiative() -> (Zone, Zone, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let initiative = scenario
        .add_enchantment_from_oracle(P0, "Legion's Initiative", LEGIONS_INITIATIVE)
        .id();
    let bear = scenario.add_creature(P0, "My Bear", 2, 2).id();
    let mut runner = scenario.build();
    give_mana(&mut runner, &[ManaType::Red, ManaType::White]);
    let ability = runner.state().objects[&initiative]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("ChangeZoneAll"))
        .expect("the exile ability");
    runner.activate(initiative, ability).resolve();
    answer_prompts(&mut runner);
    let after_exile = runner.state().objects[&bear].zone;
    let mut saw_return = false;
    for _ in 0..30 {
        if runner.state().phase == Phase::BeginCombat
            && runner.state().stack.is_empty()
            && runner.state().objects[&bear].zone == Zone::Battlefield
        {
            saw_return = true;
            break;
        }
        if runner.state().phase > Phase::BeginCombat {
            break;
        }
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.first().cloned() else {
            break;
        };
        runner.act(action).expect("act");
    }
    assert!(
        saw_return,
        "reach guard: reached the beginning of combat with the bear back"
    );
    let obj = &runner.state().objects[&bear];
    (after_exile, obj.zone, obj.has_keyword(&Keyword::Haste))
}

/// CR 603.7a: exiled now, back with haste at the beginning of the next combat.
#[test]
fn legions_initiative_returns_the_creatures_with_haste_at_the_next_combat() {
    assert_eq!(legions_initiative(), (Zone::Exile, Zone::Battlefield, true));
}

// ---------------------------------------------------------------------------
// Sphinx of Foresight — "You may reveal this card from your opening hand. If
// you do, scry 3 at the beginning of your first upkeep." (CR 103.6 + CR 603.7)
// ---------------------------------------------------------------------------

const SPHINX_OF_FORESIGHT: &str = "You may reveal this card from your opening hand. If you do, scry 3 at the beginning of your first upkeep.\nFlying\nAt the beginning of your upkeep, scry 1.";

#[test]
fn sphinx_of_foresight_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Sphinx of Foresight",
        &["Flying"],
        &["Creature"],
        &["Sphinx"],
        SPHINX_OF_FORESIGHT,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0's library is the Sphinx plus eleven fillers (the scry needs cards left
/// after the opening draw); with the fixed seed the Sphinx is in the opening
/// hand, and the reach guard checks that the reveal was offered. Reveals when
/// `reveal`. Returns how many cards the first scry
/// at P0's first upkeep looks at (0 = no scry prompt).
fn sphinx_first_upkeep_scry(reveal: bool) -> usize {
    sphinx_scry_with(reveal, SPHINX_OF_FORESIGHT)
}

fn sphinx_scry_with(reveal: bool, text: &str) -> usize {
    use engine::game::zones::create_object;
    use engine::game::{apply, start_game_with_starting_player};
    use engine::types::actions::MulliganChoice;
    use engine::types::identifiers::CardId;
    use engine::types::player::PlayerId;
    let mut state = engine::types::game_state::GameState::new(
        engine::types::format::FormatConfig::standard(),
        2,
        42,
    );
    let parsed = engine::parser::parse_oracle_text(
        text,
        "Sphinx of Foresight",
        &["Flying".to_string()],
        &["Creature".to_string()],
        &["Sphinx".to_string()],
    );
    for player in [PlayerId(0), PlayerId(1)] {
        for i in 0..12 {
            let card_id = CardId(state.next_object_id);
            let sphinx = player == PlayerId(0) && i == 0;
            let name = if sphinx {
                "Sphinx of Foresight".to_string()
            } else {
                format!("Filler {i}")
            };
            let id = create_object(&mut state, card_id, player, name, Zone::Library);
            if sphinx {
                let obj = state.objects.get_mut(&id).unwrap();
                obj.abilities = std::sync::Arc::new(parsed.abilities.clone());
                obj.base_abilities = obj.abilities.clone();
            }
        }
    }
    let result = start_game_with_starting_player(&mut state, PlayerId(0));
    state.waiting_for = result.waiting_for;
    let mut saw_offer = false;
    for _ in 0..40 {
        match state.waiting_for.clone() {
            WaitingFor::MulliganDecision { pending, .. } => {
                let player = pending.first().expect("a pending player").player;
                let result = apply(
                    &mut state,
                    player,
                    GameAction::MulliganDecision {
                        choice: MulliganChoice::Keep,
                    },
                )
                .expect("keep");
                state.waiting_for = result.waiting_for;
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                saw_offer = true;
                let result = apply(
                    &mut state,
                    player,
                    GameAction::DecideOptionalEffect { accept: reveal },
                )
                .expect("answer the reveal");
                state.waiting_for = result.waiting_for;
            }
            WaitingFor::ScryChoice { cards, .. } => {
                assert!(saw_offer, "reach guard: the reveal was offered");
                return cards.len();
            }
            WaitingFor::Priority { player } => {
                if state.phase > Phase::Upkeep || state.turn_number > 1 {
                    break;
                }
                let result = apply(&mut state, player, GameAction::PassPriority).expect("pass");
                state.waiting_for = result.waiting_for;
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(saw_offer, "reach guard: the reveal was offered");
    0
}

/// CR 103.6: revealed — scry 3 at the first upkeep.
#[test]
fn sphinx_of_foresight_revealed_scries_three_at_the_first_upkeep() {
    assert_eq!(sphinx_first_upkeep_scry(true), 3);
}

/// Control: not revealed — no scry.
#[test]
fn sphinx_of_foresight_not_revealed_scries_nothing() {
    assert_eq!(sphinx_first_upkeep_scry(false), 0);
}

// ---------------------------------------------------------------------------
// Intrepid Adversary — "When this creature enters, you may pay {1}{W} any
// number of times. When you pay this cost one or more times, put that many
// valor counters on this creature." (CR 107.1c + CR 603.12)
// ---------------------------------------------------------------------------

const INTREPID_ADVERSARY: &str = "Lifelink\nWhen this creature enters, you may pay {1}{W} any number of times. When you pay this cost one or more times, put that many valor counters on this creature.\nCreatures you control get +1/+1 for each valor counter on this creature.";

#[test]
fn intrepid_adversary_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Intrepid Adversary",
        &["Lifelink"],
        &["Creature"],
        &["Human", "Soldier"],
        INTREPID_ADVERSARY,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

fn valor() -> engine::types::counter::CounterType {
    engine::types::counter::CounterType::Generic("valor".to_string())
}

/// Cast Intrepid Adversary with {1}{W}{1}{W} floating and pay `times` times.
/// Returns (valor counters, a Bear's power, mana left in the pool).
fn intrepid_adversary(times: Option<u32>) -> (u32, i32, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let adversary = scenario
        .add_creature_to_hand_from_oracle(P0, "Intrepid Adversary", 3, 1, INTREPID_ADVERSARY)
        .with_mana_cost(free())
        .id();
    let bear = scenario.add_creature(P0, "My Bear", 2, 2).id();
    let mut runner = scenario.build();
    give_mana(
        &mut runner,
        &[
            ManaType::White,
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    assert!(try_cast(&mut runner, adversary), "cast");
    for _ in 0..40 {
        let waiting = runner.state().waiting_for.clone();
        if let WaitingFor::Priority { .. } = waiting {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = match (&waiting, times) {
            (WaitingFor::OptionalEffectChoice { .. }, None) => {
                GameAction::DecideOptionalEffect { accept: false }
            }
            (WaitingFor::OptionalEffectChoice { .. }, Some(_)) => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            _ => actions
                .iter()
                .find(|a| {
                    times.is_some_and(
                        |t| matches!(a, GameAction::SubmitPayAmount { amount } if *amount == t),
                    )
                })
                .or_else(|| actions.first())
                .cloned()
                .expect("a legal action"),
        };
        runner.act(action).expect("act");
    }
    let counters = runner.state().objects[&adversary]
        .counters
        .get(&valor())
        .copied()
        .unwrap_or(0);
    let pool = runner.state().players[0].mana_pool.total();
    (counters, power_of(&runner, bear), pool)
}

/// CR 107.1c: paid twice — two valor counters, the Bear is 4/4, all mana spent.
#[test]
fn intrepid_adversary_paid_twice_gets_two_valor_counters() {
    assert_eq!(intrepid_adversary(Some(2)), (2, 4, 0));
}

/// Paid once — one counter, two mana left.
#[test]
fn intrepid_adversary_paid_once_gets_one_valor_counter() {
    assert_eq!(intrepid_adversary(Some(1)), (1, 3, 2));
}

/// Control: declined — no counter, no mana spent.
#[test]
fn intrepid_adversary_declined_gets_nothing() {
    assert_eq!(intrepid_adversary(None), (0, 2, 4));
}

// ---------------------------------------------------------------------------
// Bloodthirsty Adversary — same repeated payment, then "exile up to that many
// target instant and/or sorcery cards … and copy them. You may cast any number
// of the copies without paying their mana costs." The copy of a TARGETED exile
// followed by that free cast does not cast a copy: accepting it granted a cast
// of the exiled original, which then left exile for the graveyard (CR 707.12
// keeps the card exiled). Coverage now reports it; Arcane Bombardment, whose
// copies come from "each card exiled with this", does cast the copy (control).
// ---------------------------------------------------------------------------

const BLOODTHIRSTY_ADVERSARY: &str = "Haste\nWhen this creature enters, you may pay {2}{R} any number of times. When you pay this cost one or more times, put that many +1/+1 counters on this creature, then exile up to that many target instant and/or sorcery cards with mana value 3 or less from your graveyard and copy them. You may cast any number of the copies without paying their mana costs.";

#[test]
fn bloodthirsty_adversary_reports_only_the_copy_cast_gap() {
    let gaps = gaps_with_subtypes(
        "Bloodthirsty Adversary",
        &["Haste"],
        &["Creature"],
        &["Vampire"],
        BLOODTHIRSTY_ADVERSARY,
    );
    assert_eq!(
        gaps,
        vec!["ResolverFeature:structural:targeted_exile_copy_casts_original".to_string()]
    );
}

const ARCANE_BOMBARDMENT: &str = "Whenever you cast your first instant or sorcery spell each turn, exile an instant or sorcery card at random from your graveyard. Then copy each card exiled with this enchantment. You may cast any number of the copies.";
const ZAP: &str = "Zap deals 2 damage to each opponent.";

/// Cast `spell_text` (free) with Zap in the graveyard, accept every "you may",
/// cast anything offered. Returns (Zap's zone, P1 life).
fn copy_cast(spell_text: &str, with_bombardment: bool) -> (Zone, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if with_bombardment {
        scenario.add_enchantment_from_oracle(P0, "Arcane Bombardment", ARCANE_BOMBARDMENT);
    }
    let zap = scenario
        .add_spell_to_graveyard(P0, "Zap", true)
        .from_oracle_text(ZAP)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let spell = scenario
        .add_spell_to_hand(P0, "Spell", true)
        .from_oracle_text(spell_text)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "cast");
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        let actions = engine::ai_support::legal_actions(runner.state());
        if let WaitingFor::Priority { .. } = waiting {
            if let Some(cast) = actions
                .iter()
                .find(|a| matches!(a, GameAction::CastSpell { .. }))
            {
                runner.act(cast.clone()).expect("cast");
                continue;
            }
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains(&format!("{zap:?}")))
            .or_else(|| actions.iter().find(|a| format!("{a:?}").contains("true")))
            .or_else(|| actions.first())
            .cloned()
            .expect("a legal action");
        runner.act(action).expect("act");
    }
    (
        runner.state().objects[&zap].zone,
        runner.state().players[1].life,
    )
}

/// Control: Arcane Bombardment casts a COPY — 2 damage, Zap stays exiled.
#[test]
fn arcane_bombardment_casts_the_copy_and_keeps_the_card_exiled() {
    assert_eq!(copy_cast("You gain 1 life.", true), (Zone::Exile, 18));
    let gaps = gaps_with_subtypes(
        "Arcane Bombardment",
        &[],
        &["Enchantment"],
        &[],
        ARCANE_BOMBARDMENT,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// MEASURED: Bloodthirsty Adversary paid once — the counter lands, Zap is
/// exiled, but the free cast that follows is a cast of Zap ITSELF (it ends in
/// the graveyard), not of a copy. This is why coverage reports the card.
#[test]
fn bloodthirsty_adversary_copy_cast_casts_the_original() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let adversary = scenario
        .add_creature_to_hand_from_oracle(
            P0,
            "Bloodthirsty Adversary",
            2,
            2,
            BLOODTHIRSTY_ADVERSARY,
        )
        .with_mana_cost(free())
        .id();
    let zap = scenario
        .add_spell_to_graveyard(P0, "Zap", true)
        .from_oracle_text(ZAP)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    give_mana(
        &mut runner,
        &[ManaType::Red, ManaType::Colorless, ManaType::Colorless],
    );
    assert!(try_cast(&mut runner, adversary), "cast");
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        let actions = engine::ai_support::legal_actions(runner.state());
        if let WaitingFor::Priority { .. } = waiting {
            if let Some(cast) = actions
                .iter()
                .find(|a| matches!(a, GameAction::CastSpell { .. }))
            {
                runner.act(cast.clone()).expect("cast");
                continue;
            }
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let action = actions
            .iter()
            .find(|a| matches!(a, GameAction::SubmitPayAmount { amount: 1 }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{zap:?}")))
            })
            .or_else(|| actions.iter().find(|a| format!("{a:?}").contains("true")))
            .or_else(|| actions.first())
            .cloned()
            .expect("a legal action");
        runner.act(action).expect("act");
    }
    let counters = runner.state().objects[&adversary]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    assert_eq!(counters, 1);
    assert_eq!(runner.state().objects[&zap].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Command the Stage — "At the beginning of each upkeep, if an opponent was
// dealt noncombat damage last turn, return this card from your graveyard to
// your hand." (CR 120.2 + CR 603.4)
// ---------------------------------------------------------------------------

const COMMAND_THE_STAGE: &str = "Create a 2/2 colorless Wizard Soldier creature token named Cadet, then put a +1/+1 counter on each other Wizard token you control.\nAt the beginning of each upkeep, if an opponent was dealt noncombat damage last turn, return this card from your graveyard to your hand.";

#[test]
fn command_the_stage_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Command the Stage",
        &[],
        &["Sorcery"],
        &[],
        COMMAND_THE_STAGE,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Command the Stage in P0's graveyard; P0 casts `spell_text` this turn, then
/// the game moves to the next turn's upkeep. Returns the card's zone there.
fn command_the_stage_after(spell_text: &str) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let stage = scenario
        .add_spell_to_graveyard(P0, "Command the Stage", false)
        .from_oracle_text(COMMAND_THE_STAGE)
        .id();
    let spell = scenario
        .add_spell_to_hand(P0, "Spell", true)
        .from_oracle_text(spell_text)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "cast");
    answer_prompts(&mut runner);
    let turn = runner.state().turn_number;
    for _ in 0..80 {
        if runner.state().turn_number > turn && runner.state().phase > Phase::Upkeep {
            break;
        }
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.first().cloned() else {
            break;
        };
        runner.act(action).expect("act");
    }
    assert!(
        runner.state().turn_number > turn,
        "reach guard: the next turn began"
    );
    runner.state().objects[&stage].zone
}

/// Noncombat damage to the opponent this turn: back to hand at the next upkeep.
#[test]
fn command_the_stage_returns_after_noncombat_damage() {
    assert_eq!(
        command_the_stage_after("Zap deals 2 damage to each opponent."),
        Zone::Hand
    );
}

/// Control: life LOSS is not damage — the card stays in the graveyard.
#[test]
fn command_the_stage_stays_after_life_loss_only() {
    assert_eq!(
        command_the_stage_after("Each opponent loses 2 life."),
        Zone::Graveyard
    );
}

/// Control: damage to the caster's own face is not an opponent's.
#[test]
fn command_the_stage_stays_when_only_you_are_dealt_damage() {
    assert_eq!(
        command_the_stage_after("Zap deals 2 damage to you."),
        Zone::Graveyard
    );
}
