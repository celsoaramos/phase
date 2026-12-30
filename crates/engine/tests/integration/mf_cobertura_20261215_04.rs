//! Cartas da fila de cobertura do motor (rodada das 04h UTC de 15/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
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

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

// ---------------------------------------------------------------------------
// Kaya, Intangible Slayer −3 — "Exile target creature or enchantment. If it
// wasn't an Aura, create a token that's a copy of it, except it's a 1/1 white
// Spirit creature with flying in addition to its other types." (CR 608.2h)
// ---------------------------------------------------------------------------

const KAYA: &str = "Hexproof\n[+2]: Each opponent loses 3 life and you gain 3 life.\n[0]: You draw two cards. Then each opponent may scry 1.\n[−3]: Exile target creature or enchantment. If it wasn't an Aura, create a token that's a copy of it, except it's a 1/1 white Spirit creature with flying in addition to its other types.";

#[test]
fn kaya_intangible_slayer_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Kaya, Intangible Slayer",
        &["Hexproof"],
        &["Legendary", "Planeswalker"],
        &["Kaya"],
        KAYA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P1 has a 3/3 creature enchanted by its own Aura. Kaya's −3 targets
/// `pick(creature, aura)`; returns the runner and the ids.
fn kaya_minus_three(target_aura: bool) -> (GameRunner, ObjectId, ObjectId) {
    use engine::game::effects::attach;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P1, "Big Bear", 3, 3).id();
    let aura = scenario
        .add_enchantment_from_oracle(P1, "Test Aura", "Enchant creature")
        .with_subtypes(vec!["Aura"])
        .id();
    let kaya = scenario
        .add_planeswalker_from_oracle(P0, "Kaya, Intangible Slayer", "Kaya", 7, KAYA)
        .id();
    let mut runner = scenario.build();
    attach::attach_to(runner.state_mut(), aura, bear);
    let target = if target_aura { aura } else { bear };
    runner.activate(kaya, 2).target_object(target).resolve();
    (runner, bear, aura)
}

fn p0_tokens(runner: &GameRunner) -> Vec<ObjectId> {
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.controller == P0 && o.is_token)
        .map(|o| o.id)
        .collect()
}

/// A creature (not an Aura) is exiled and P0 gets a 1/1 flying Spirit copy.
#[test]
fn kaya_minus_three_copies_an_exiled_creature() {
    let (runner, bear, _) = kaya_minus_three(false);
    assert_eq!(
        zone_of(&runner, bear),
        Zone::Exile,
        "the creature is exiled"
    );
    let tokens = p0_tokens(&runner);
    assert_eq!(tokens.len(), 1, "one token copy");
    let token = &runner.state().objects[&tokens[0]];
    assert_eq!(token.name, "Big Bear");
    assert_eq!((token.power, token.toughness), (Some(1), Some(1)));
}

/// Control: an Aura is exiled and no token is created.
#[test]
fn kaya_minus_three_does_not_copy_an_aura() {
    let (runner, bear, aura) = kaya_minus_three(true);
    assert_eq!(zone_of(&runner, aura), Zone::Exile, "the Aura is exiled");
    assert_eq!(
        zone_of(&runner, bear),
        Zone::Battlefield,
        "the creature stays"
    );
    assert!(p0_tokens(&runner).is_empty(), "no token for an Aura");
}

// ---------------------------------------------------------------------------
// Modify Memory — "Exchange control of two target creatures controlled by
// different players. If you control neither creature, draw three cards."
// ---------------------------------------------------------------------------

const MODIFY_MEMORY: &str = "Exchange control of two target creatures controlled by different players. If you control neither creature, draw three cards.";

#[test]
fn modify_memory_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Modify Memory", &[], &["Sorcery"], &[], MODIFY_MEMORY);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Three players. P0 casts Modify Memory on `a` and `b` (controlled by two
/// different players). Returns the runner, the two creatures and P0's hand
/// size before casting.
fn modify_memory(mine_involved: bool) -> (GameRunner, ObjectId, ObjectId, usize) {
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 5]);
    let a_owner = if mine_involved { P0 } else { p2 };
    let a = scenario.add_creature(a_owner, "Creature A", 2, 2).id();
    let b = scenario.add_creature(P1, "Creature B", 3, 3).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Modify Memory", false, MODIFY_MEMORY)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len();
    runner.cast(spell).target_objects(&[a, b]).resolve();
    (runner, a, b, hand_before)
}

/// The two creatures belong to the opponents: they swap and P0 (who controls
/// neither) draws three.
#[test]
fn modify_memory_draws_three_when_you_control_neither_creature() {
    let (runner, a, b, hand_before) = modify_memory(false);
    assert_eq!(runner.state().objects[&a].controller, P1, "A goes to P1");
    assert_eq!(runner.state().objects[&b].controller.0, 2, "B goes to P2");
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand_before - 1 + 3,
        "drew three"
    );
}

/// Control: one creature is P0's — after the swap P0 controls the other, so no draw.
#[test]
fn modify_memory_does_not_draw_when_you_control_one_creature() {
    let (runner, a, b, hand_before) = modify_memory(true);
    assert_eq!(runner.state().objects[&a].controller, P1, "A goes to P1");
    assert_eq!(runner.state().objects[&b].controller, P0, "B comes to P0");
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand_before - 1,
        "no draw"
    );
}

// ---------------------------------------------------------------------------
// Getaway Glamer — "+ {2} — Destroy target creature if no other creature has
// greater power." (CR 208.1 + CR 608.2c)
// ---------------------------------------------------------------------------

const GETAWAY_GLAMER: &str = "Spree (Choose one or more additional costs.)\n+ {1} — Exile target nontoken creature. Return it to the battlefield under its owner's control at the beginning of the next end step.\n+ {2} — Destroy target creature if no other creature has greater power.";

#[test]
fn getaway_glamer_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Getaway Glamer",
        &["Spree"],
        &["Instant"],
        &[],
        GETAWAY_GLAMER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P1 has a 4/4 and a 2/2, P0 a 3/3. Glamer's second mode targets `pick`.
fn glamer_on(pick_big: bool) -> (GameRunner, ObjectId, ObjectId) {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let big = scenario.add_creature(P1, "Big One", 4, 4).id();
    let small = scenario.add_creature(P1, "Small One", 2, 2).id();
    scenario.add_creature(P0, "Middle One", 3, 3);
    for _ in 0..2 {
        scenario.add_basic_land(P0, ManaColor::White);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Getaway Glamer", true, GETAWAY_GLAMER)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    let target = if pick_big { big } else { small };
    runner
        .cast(spell)
        .modes(&[1])
        .target_object(target)
        .resolve();
    (runner, big, small)
}

/// The creature with the greatest power is destroyed.
#[test]
fn getaway_glamer_destroys_the_creature_with_greatest_power() {
    let (runner, big, small) = glamer_on(true);
    assert_eq!(zone_of(&runner, big), Zone::Graveyard, "the 4/4 dies");
    assert_eq!(zone_of(&runner, small), Zone::Battlefield);
}

/// Control: a creature with less power than another one survives.
#[test]
fn getaway_glamer_spares_a_creature_outpowered_by_another() {
    let (runner, big, small) = glamer_on(false);
    assert_eq!(
        zone_of(&runner, small),
        Zone::Battlefield,
        "the 2/2 survives"
    );
    assert_eq!(zone_of(&runner, big), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Dreadlight Monstrosity — "{3}{U}{U}: This creature can't be blocked this
// turn. Activate only if you own a card in exile." (CR 602.5b + CR 406.1)
// ---------------------------------------------------------------------------

const DREADLIGHT: &str = "Ward {2} (Whenever this creature becomes the target of a spell or ability an opponent controls, counter it unless that player pays {2}.)\n{3}{U}{U}: This creature can't be blocked this turn. Activate only if you own a card in exile.";

#[test]
fn dreadlight_monstrosity_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Dreadlight Monstrosity",
        &["Ward"],
        &["Creature"],
        &["Horror"],
        DREADLIGHT,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Tries to activate the ability with five Islands; `exiled_owner` puts a
/// land card owned by that player in exile first.
fn dreadlight_activation(exiled_owner: Option<engine::types::player::PlayerId>) -> bool {
    use engine::types::game_state::CastPaymentMode;
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let monster = scenario
        .add_creature_from_oracle(P0, "Dreadlight Monstrosity", 5, 5, DREADLIGHT)
        .id();
    for _ in 0..5 {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    if let Some(owner) = exiled_owner {
        scenario.add_land_to_exile(owner, "Exiled Land");
    }
    let mut runner = scenario.build();
    let index = runner.state().objects[&monster]
        .abilities
        .iter()
        .position(|a| {
            a.description
                .as_deref()
                .is_some_and(|d| d.contains("can't be blocked"))
        })
        .expect("the activated ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: monster,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

/// With a card P0 owns in exile, the ability can be activated.
#[test]
fn dreadlight_activates_with_an_owned_card_in_exile() {
    assert!(dreadlight_activation(Some(P0)));
}

/// Control: nothing in exile, or only an opponent's card — no activation.
#[test]
fn dreadlight_cannot_activate_without_an_owned_card_in_exile() {
    assert!(!dreadlight_activation(None), "empty exile");
    assert!(!dreadlight_activation(Some(P1)), "only the opponent's card");
}

// ---------------------------------------------------------------------------
// Ludevic, Necro-Alchemist — "At the beginning of each player's end step, that
// player may draw a card if a player other than you lost life this turn."
// (CR 119.3 + CR 102.1)
// ---------------------------------------------------------------------------

const LUDEVIC: &str = "At the beginning of each player's end step, that player may draw a card if a player other than you lost life this turn.\nPartner (You can have two commanders if both have partner.)";

#[test]
fn ludevic_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Ludevic, Necro-Alchemist",
        &["Partner"],
        &["Legendary", "Creature"],
        &["Human", "Wizard"],
        LUDEVIC,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controls Ludevic. In P0's main phase a 2-damage spell hits `victim`;
/// then the game runs to P0's end step, accepting the "may". Returns P0's hand
/// size change across the end step (the spell itself already left the hand).
fn ludevic_draws(victim: engine::types::player::PlayerId) -> i64 {
    ludevic_draws_with(victim, LUDEVIC)
}

fn ludevic_draws_with(victim: engine::types::player::PlayerId, oracle: &str) -> i64 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 5]);
    scenario.add_creature_from_oracle(P0, "Ludevic, Necro-Alchemist", 1, 4, oracle);
    let zap = scenario
        .add_spell_to_hand_from_oracle(P0, "Zap", true, "Zap deals 2 damage to any target.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(zap).target_player(victim).resolve();
    let before = runner.state().players[0].hand.len() as i64;
    let start_turn = runner.state().turn_number;
    for _ in 0..80 {
        let state = runner.state();
        if state.phase == Phase::Cleanup || state.turn_number > start_turn {
            break;
        }
        match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![],
                        bands: vec![],
                    })
                    .expect("no attack");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept the may");
            }
            WaitingFor::Priority { .. } => runner.pass_both_players(),
            _ => answer_prompts(&mut runner),
        }
    }
    runner.state().players[0].hand.len() as i64 - before
}

/// The opponent lost life this turn: P0 draws at its end step.
#[test]
fn ludevic_draws_when_another_player_lost_life() {
    assert_eq!(ludevic_draws(P1), 1);
}

/// Control: only Ludevic's controller lost life — no draw.
#[test]
fn ludevic_does_not_draw_when_only_you_lost_life() {
    assert_eq!(ludevic_draws(P0), 0);
}

/// Plays out the current turn (no attacks, accepting every "may") until it ends.
fn finish_turn(runner: &mut GameRunner) {
    let start_turn = runner.state().turn_number;
    for _ in 0..80 {
        let state = runner.state();
        if state.phase == Phase::Cleanup || state.turn_number > start_turn {
            break;
        }
        match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![],
                        bands: vec![],
                    })
                    .expect("no attack");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept the may");
            }
            WaitingFor::Priority { .. } => runner.pass_both_players(),
            _ => answer_prompts(runner),
        }
    }
}

// ---------------------------------------------------------------------------
// Ennis, Debate Moderator — "At the beginning of your end step, if one or more
// cards were put into exile this turn, put a +1/+1 counter on Ennis."
// ---------------------------------------------------------------------------

const ENNIS: &str = "When Ennis enters, exile up to one other target creature you control. Return that card to the battlefield under its owner's control at the beginning of the next end step.\nAt the beginning of your end step, if one or more cards were put into exile this turn, put a +1/+1 counter on Ennis.";

#[test]
fn ennis_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Ennis, Debate Moderator",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Advisor"],
        ENNIS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Ennis on P0's battlefield; when `exile` P0 exiles P1's creature in the main
/// phase. Returns the +1/+1 counters on Ennis after P0's end step.
fn ennis_counters(exile: bool) -> u32 {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ennis = scenario
        .add_creature_from_oracle(P0, "Ennis, Debate Moderator", 1, 1, ENNIS)
        .id();
    let victim = scenario.add_creature(P1, "Victim", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Banish", true, "Exile target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    if exile {
        runner.cast(spell).target_object(victim).resolve();
        assert_eq!(zone_of(&runner, victim), Zone::Exile);
    }
    finish_turn(&mut runner);
    runner.state().objects[&ennis]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// A card was exiled this turn: Ennis gets a +1/+1 counter.
#[test]
fn ennis_grows_when_a_card_was_exiled() {
    assert_eq!(ennis_counters(true), 1);
}

/// Control: nothing exiled — no counter.
#[test]
fn ennis_does_not_grow_without_an_exile() {
    assert_eq!(ennis_counters(false), 0);
}

// ---------------------------------------------------------------------------
// Sarevok, Deathbringer — "At the beginning of each player's end step, if no
// permanents left the battlefield this turn, that player loses X life, where X
// is Sarevok's power."
// ---------------------------------------------------------------------------

const SAREVOK: &str = "At the beginning of each player's end step, if no permanents left the battlefield this turn, that player loses X life, where X is Sarevok's power.\nChoose a Background (You can have a Background as a second commander.)";

#[test]
fn sarevok_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Sarevok, Deathbringer",
        // The card database stores "Choose a Background" as the Partner keyword.
        &["Partner"],
        &["Legendary", "Creature"],
        &["Human", "Knight"],
        SAREVOK,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Sarevok (5/5) is P1's; P0 plays its turn. When `kill`, P0 destroys a
/// creature in its main phase. Returns P0's life lost over the turn.
fn sarevok_life_lost(kill: bool) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P1, "Sarevok, Deathbringer", 5, 5, SAREVOK);
    let victim = scenario.add_creature(P1, "Victim", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Doom", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    let before = runner.state().players[0].life;
    if kill {
        runner.cast(spell).target_object(victim).resolve();
        assert_eq!(zone_of(&runner, victim), Zone::Graveyard);
    }
    finish_turn(&mut runner);
    before - runner.state().players[0].life
}

/// Nothing left the battlefield: the active player loses 5.
#[test]
fn sarevok_drains_when_no_permanent_left() {
    assert_eq!(sarevok_life_lost(false), 5);
}

/// Control: a creature died this turn — no life loss.
#[test]
fn sarevok_does_not_drain_after_a_permanent_left() {
    assert_eq!(sarevok_life_lost(true), 0);
}

// ---------------------------------------------------------------------------
// Cerebral Vortex — "Target player draws two cards, then ~ deals damage to that
// player equal to the number of cards they've drawn this turn." (CR 121.1)
// ---------------------------------------------------------------------------

const CEREBRAL_VORTEX: &str = "Target player draws two cards, then Cerebral Vortex deals damage to that player equal to the number of cards they've drawn this turn.";

#[test]
fn cerebral_vortex_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Cerebral Vortex", &[], &["Instant"], &[], CEREBRAL_VORTEX);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Before the Vortex, `pre_drawer` (if any) draws one card with another spell.
/// Then P0 casts Cerebral Vortex on P1. Returns the damage P1 took.
fn vortex_damage(pre_drawer: Option<engine::types::player::PlayerId>) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 5]);
    scenario.with_library_top(P1, &["Library Card"; 5]);
    let divination = scenario
        .add_spell_to_hand_from_oracle(P0, "Peek", true, "Target player draws a card.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let vortex = scenario
        .add_spell_to_hand_from_oracle(P0, "Cerebral Vortex", true, CEREBRAL_VORTEX)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    if let Some(who) = pre_drawer {
        runner.cast(divination).target_player(who).resolve();
    }
    let before = runner.state().players[1].life;
    runner.cast(vortex).target_player(P1).resolve();
    before - runner.state().players[1].life
}

/// P1 draws two: 2 damage.
#[test]
fn cerebral_vortex_deals_damage_for_the_cards_drawn() {
    assert_eq!(vortex_damage(None), 2);
}

/// P1 had already drawn one card this turn: 3 damage.
#[test]
fn cerebral_vortex_counts_the_targets_earlier_draws() {
    assert_eq!(vortex_damage(Some(P1)), 3);
}

/// Control: the caster's own draw does not count — still 2.
#[test]
fn cerebral_vortex_ignores_the_casters_draws() {
    assert_eq!(vortex_damage(Some(P0)), 2);
}

// ---------------------------------------------------------------------------
// Shadow of Doubt — "Players can't search libraries this turn. Draw a card."
// (CR 701.23 + CR 611.2a)
// ---------------------------------------------------------------------------

const SHADOW_OF_DOUBT: &str = "({U/B} can be paid with either {U} or {B}.)\nPlayers can't search libraries this turn.\nDraw a card.";

#[test]
fn shadow_of_doubt_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Shadow of Doubt", &[], &["Instant"], &[], SHADOW_OF_DOUBT);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 may cast Shadow of Doubt, then a tutor. Returns where the library card
/// ended up and P0's hand size after the Shadow resolved (before the tutor).
fn tutor_after_shadow(cast_shadow: bool) -> (Zone, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let wanted = scenario.add_card_to_library_top(P0, "Wanted Card");
    scenario.add_card_to_library_top(P0, "Top Card");
    let shadow = scenario
        .add_spell_to_hand_from_oracle(P0, "Shadow of Doubt", true, SHADOW_OF_DOUBT)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let tutor = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Tutor",
            true,
            "Search your library for a card, put that card into your hand, then shuffle.",
        )
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    if cast_shadow {
        runner.cast(shadow).resolve();
    }
    let hand_after_shadow = runner.state().players[0].hand.len();
    runner.cast(tutor).resolve();
    if let WaitingFor::SearchChoice { cards, .. } = &runner.state().waiting_for {
        assert!(cards.contains(&wanted));
        runner
            .act(GameAction::SelectCards {
                cards: vec![wanted],
            })
            .expect("pick the wanted card");
    }
    answer_prompts(&mut runner);
    (zone_of(&runner, wanted), hand_after_shadow)
}

/// The Shadow draws a card and the tutor that follows finds nothing.
#[test]
fn shadow_of_doubt_stops_searches_this_turn() {
    let (zone, hand) = tutor_after_shadow(true);
    assert_eq!(hand, 2, "Shadow drew a card (tutor + the drawn card)");
    assert_eq!(zone, Zone::Library);
}

/// Control: without the Shadow the tutor finds the card.
#[test]
fn tutor_finds_the_card_without_shadow_of_doubt() {
    let (zone, _) = tutor_after_shadow(false);
    assert_eq!(zone, Zone::Hand);
}

// ---------------------------------------------------------------------------
// Kumena's Awakening — "At the beginning of your upkeep, each player draws a
// card. If you have the city's blessing, instead only you draw a card."
// (CR 614.1a + CR 702.131a)
// ---------------------------------------------------------------------------

const KUMENAS_AWAKENING: &str = "Ascend (If you control ten or more permanents, you get the city's blessing for the rest of the game.)\nAt the beginning of your upkeep, each player draws a card. If you have the city's blessing, instead only you draw a card.";

#[test]
fn kumenas_awakening_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Kumena's Awakening",
        &["Ascend"],
        &["Enchantment"],
        &[],
        KUMENAS_AWAKENING,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Runs P0's upkeep and draw step with Kumena's Awakening. Returns the cards
/// each player drew (P0 includes the draw step's card).
fn kumena_draws(blessing: bool) -> (usize, usize) {
    let mut scenario = GameScenario::new();
    let mut enchantment = scenario.add_creature(P0, "Kumena's Awakening", 0, 0);
    enchantment.from_oracle_text(KUMENAS_AWAKENING);
    let enchantment = enchantment.id();
    scenario.with_library_top(P0, &["Library Card"; 5]);
    scenario.with_library_top(P1, &["Library Card"; 5]);
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&enchantment)
        .unwrap()
        .card_types
        .core_types = vec![CoreType::Enchantment];
    if blessing {
        runner.state_mut().city_blessing.insert(P0);
    }
    runner.state_mut().turn_number = 2;
    runner.state_mut().phase = Phase::Untap;
    runner.state_mut().active_player = P0;
    runner.state_mut().priority_player = P0;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P0 };
    let before = (
        runner.state().players[0].hand.len(),
        runner.state().players[1].hand.len(),
    );
    runner.auto_advance_to_main_phase();
    runner.advance_until_stack_empty();
    (
        runner.state().players[0].hand.len() - before.0,
        runner.state().players[1].hand.len() - before.1,
    )
}

/// With the city's blessing only P0 draws (plus its draw step).
#[test]
fn kumenas_awakening_with_blessing_only_you_draw() {
    assert_eq!(kumena_draws(true), (2, 0));
}

/// Control: without the blessing each player draws.
#[test]
fn kumenas_awakening_without_blessing_each_player_draws() {
    assert_eq!(kumena_draws(false), (2, 1));
}

// ---------------------------------------------------------------------------
// Clockwork Servant — "Adamant — When this creature enters, if at least three
// mana of the same color was spent to cast it, draw a card." (CR 601.2h)
// ---------------------------------------------------------------------------

const CLOCKWORK_SERVANT: &str = "Adamant — When this creature enters, if at least three mana of the same color was spent to cast it, draw a card.";

#[test]
fn clockwork_servant_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Clockwork Servant",
        &[],
        &["Artifact", "Creature"],
        &["Construct"],
        CLOCKWORK_SERVANT,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Casts Clockwork Servant ({5}) paying exactly the given pool. Returns the
/// cards drawn.
fn clockwork_draws(paid: &[(engine::types::mana::ManaType, usize)]) -> usize {
    use engine::types::mana::ManaUnit;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 3]);
    let servant = scenario
        .add_creature_to_hand_from_oracle(P0, "Clockwork Servant", 2, 3, CLOCKWORK_SERVANT)
        .with_mana_cost(ManaCost::generic(5))
        .id();
    let units: Vec<ManaUnit> = paid
        .iter()
        .flat_map(|(kind, n)| vec![ManaUnit::new(*kind, ObjectId(0), false, vec![]); *n])
        .collect();
    scenario.with_mana_pool(P0, units);
    let mut runner = scenario.build();
    let before = runner.state().players[0].hand.len();
    runner.cast(servant).resolve();
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, servant), Zone::Battlefield);
    // The Servant itself left the hand.
    runner.state().players[0].hand.len() + 1 - before
}

/// Three blue and two black: three of one color — draw a card.
#[test]
fn clockwork_servant_draws_with_three_of_one_color() {
    use engine::types::mana::ManaType;
    assert_eq!(
        clockwork_draws(&[(ManaType::Blue, 3), (ManaType::Black, 2)]),
        1
    );
}

/// Control: two blue, two black and one red — no color reached three.
#[test]
fn clockwork_servant_does_not_draw_without_three_of_one_color() {
    use engine::types::mana::ManaType;
    assert_eq!(
        clockwork_draws(&[
            (ManaType::Blue, 2),
            (ManaType::Black, 2),
            (ManaType::Red, 1)
        ]),
        0
    );
}
