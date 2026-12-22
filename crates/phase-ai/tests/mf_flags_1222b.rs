//! `tactical_gate/mf_flags_1222b.rs` (MagicFinder flag a4671171, 22/12/2026): Path to
//! Exile on a 1/1 Goblin token with no text, on turn 4. The opponent gets a basic land
//! for a token. And flag 1650d63d: Thrashing Brontodon sacrificed with an
//! indestructible Xenagos as the only opposing target. Flag 12835245: Monstrous Rage on
//! an attacker that Path to Exile, already on the stack, is about to exile. Flag
//! e812b199: Take Heart ("You gain 1 life for each attacking creature you control")
//! before attackers are declared.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{Effect, QuantityExpr, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const PATH: &str = "Exile target creature. Its controller may search their library for a basic land card, put that card onto the battlefield tapped, then shuffle.";
const SWORDS: &str = "Exile target creature. Its controller gains life equal to its power.";

fn position(gz: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn scored(state: &GameState, player: PlayerId) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .map(|(action, _)| action)
        .collect()
}

fn casts(actions: &[GameAction], card: ObjectId) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == card))
}

/// Whether the AI keeps the cast the engine offers.
fn keeps_cast(state: &GameState, player: PlayerId, card: ObjectId) -> bool {
    let offered: Vec<_> = engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect();
    assert!(casts(&offered, card), "precondition: the engine offers it");
    casts(&scored(state, player), card)
}

/// P0 is the robot, in its main phase with the mana for a one-drop removal spell.
/// `tokens` are the powers of P1's textless Goblin tokens.
fn board(spell: (&str, &str), tokens: &[i32], real_creature: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, ManaColor::White);
    let card = scenario
        .add_spell_to_hand_from_oracle(P0, spell.0, true, spell.1)
        .id();
    let ids: Vec<_> = tokens
        .iter()
        .map(|power| scenario.add_creature(P1, "Goblin", *power, 1).id())
        .collect();
    if real_creature {
        scenario.add_creature(P1, "Dreadhorde Arcanist", 1, 3);
    }
    let mut runner = scenario.build();
    let state = runner.state_mut();
    for id in ids {
        state.objects.get_mut(&id).unwrap().is_token = true;
    }
    state.active_player = P0;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    (runner, card)
}

#[test]
fn flag_a4671171_path_is_not_spent_on_a_textless_goblin_token() {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-a4671171-path-to-exile.json.gz"
    ));
    let path = *state
        .objects
        .iter()
        .find(|(_, o)| o.name == "Path to Exile" && o.owner == P1)
        .expect("Path to Exile in the robot's hand")
        .0;
    assert!(!keeps_cast(&state, P1, path));
}

#[test]
fn path_waits_while_only_small_tokens_are_in_play() {
    let (runner, path) = board(("Path to Exile", PATH), &[1, 1], false);
    assert!(!keeps_cast(runner.state(), P0, path));
}

#[test]
fn path_stays_available_for_a_card_or_a_bigger_token() {
    let (runner, path) = board(("Path to Exile", PATH), &[1], true);
    assert!(keeps_cast(runner.state(), P0, path), "a creature card");
    let (runner, path) = board(("Path to Exile", PATH), &[4], false);
    assert!(keeps_cast(runner.state(), P0, path), "a 4/1 token");
}

#[test]
fn path_stays_available_when_the_tokens_are_lethal() {
    let (mut runner, path) = board(("Path to Exile", PATH), &[1, 1], false);
    runner.state_mut().players[0].life = 2;
    assert!(keeps_cast(runner.state(), P0, path));
}

#[test]
fn removal_that_gives_no_land_is_left_to_scoring() {
    let (runner, swords) = board(("Swords to Plowshares", SWORDS), &[1], false);
    assert!(keeps_cast(runner.state(), P0, swords));
}

#[test]
fn path_takes_the_creature_card_over_the_token() {
    let (mut runner, path) = board(("Path to Exile", PATH), &[1], true);
    let card_id = runner.state().objects[&path].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: path,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ));
    let names: Vec<_> = scored(runner.state(), P0)
        .into_iter()
        .filter_map(|action| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(id)),
            } => Some(runner.state().objects[&id].name.clone()),
            _ => None,
        })
        .collect();
    assert!(
        names.iter().any(|n| n == "Dreadhorde Arcanist"),
        "{names:?}"
    );
    assert!(!names.iter().any(|n| n == "Goblin"), "{names:?}");
}

fn brontodon_position() -> (GameState, ObjectId) {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-1650d63d-thrashing-brontodon.json.gz"
    ));
    let brontodon = object_named(&state, "Thrashing Brontodon");
    (state, brontodon)
}

fn object_named(state: &GameState, name: &str) -> ObjectId {
    *state
        .battlefield
        .iter()
        .find(|id| state.objects[id].name == name)
        .unwrap_or_else(|| panic!("{name} on the battlefield"))
}

/// Whether the AI keeps the sacrifice the engine offers.
fn keeps_sacrifice(state: &GameState, source: ObjectId) -> bool {
    let activates = |actions: &[GameAction]| {
        actions.iter().any(
            |a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == source),
        )
    };
    let offered: Vec<_> = engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect();
    assert!(
        activates(&offered),
        "precondition: the engine offers the sacrifice"
    );
    activates(&scored(state, P1))
}

#[test]
fn flag_1650d63d_brontodon_is_not_sacrificed_at_an_indestructible_enchantment() {
    let (state, brontodon) = brontodon_position();
    assert!(!keeps_sacrifice(&state, brontodon));
}

#[test]
fn brontodon_keeps_its_sacrifice_when_the_enchantment_can_be_destroyed() {
    let (mut state, brontodon) = brontodon_position();
    let xenagos = object_named(&state, "Xenagos, God of Revels");
    let object = state.objects.get_mut(&xenagos).unwrap();
    object
        .keywords
        .retain(|k| *k != engine::types::keywords::Keyword::Indestructible);
    assert!(keeps_sacrifice(&state, brontodon));
}

fn hand_card(state: &GameState, name: &str) -> ObjectId {
    *state.players[1]
        .hand
        .iter()
        .find(|id| state.objects[id].name == name)
        .unwrap_or_else(|| panic!("{name} in the robot's hand"))
}

fn rage_position() -> (GameState, ObjectId) {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-12835245-monstrous-rage-into-path.json.gz"
    ));
    let rage = hand_card(&state, "Monstrous Rage");
    (state, rage)
}

#[test]
fn flag_12835245_pump_is_not_cast_on_an_attacker_about_to_be_exiled() {
    let (state, rage) = rage_position();
    assert!(!keeps_cast(&state, P1, rage));
}

#[test]
fn pump_stays_available_while_another_attacker_survives_the_stack() {
    let (mut state, rage) = rage_position();
    let scamp = object_named(&state, "Cacophony Scamp");
    let combat = state.combat.as_mut().expect("attackers are declared");
    let mut second = combat.attackers[0].clone();
    second.object_id = scamp;
    combat.attackers.push(second);
    state.objects.get_mut(&scamp).unwrap().tapped = true;
    assert!(keeps_cast(&state, P1, rage));
}

fn take_heart_position() -> (GameState, ObjectId) {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-e812b199-take-heart.json.gz"
    ));
    let take_heart = hand_card(&state, "Take Heart");
    (state, take_heart)
}

#[test]
fn flag_e812b199_take_heart_waits_for_attackers() {
    let (state, take_heart) = take_heart_position();
    assert!(!keeps_cast(&state, P1, take_heart));
}

#[test]
fn a_pump_whose_life_does_not_count_attackers_is_left_to_scoring() {
    let (mut state, take_heart) = take_heart_position();
    let object = state.objects.get_mut(&take_heart).unwrap();
    let rider = std::sync::Arc::make_mut(&mut object.abilities)[0]
        .sub_ability
        .as_mut()
        .expect("the life gain line");
    let Effect::GainLife { amount, .. } = rider.effect.as_mut() else {
        panic!("the life gain line");
    };
    *amount = QuantityExpr::Fixed { value: 3 };
    assert!(keeps_cast(&state, P1, take_heart));
}
