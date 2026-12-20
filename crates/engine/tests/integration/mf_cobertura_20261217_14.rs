//! Cartas da fila de cobertura do motor (rodada K, 17/12/2026, sessão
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

const MOUNT_VELUS_MANTICORE: &str = "At the beginning of combat on your turn, you may discard a card. When you do, this creature deals X damage to any target, where X is the number of card types the discarded card has.";

#[test]
fn mount_velus_manticore_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Mount Velus Manticore",
            &[],
            &["Creature"],
            &["Manticore"],
            MOUNT_VELUS_MANTICORE
        ),
        Vec::<String>::new()
    );
}

/// The damage the opponent takes at the beginning of combat. `discard`:
/// `None` declines; `Some(true)` discards an artifact creature card,
/// `Some(false)` an instant card.
fn manticore_damage(discard: Option<bool>) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Mount Velus Manticore", 5, 4, MOUNT_VELUS_MANTICORE);
    match discard {
        Some(true) => {
            scenario
                .add_creature_to_hand_from_oracle(P0, "Clockwork Beast", 2, 2, "")
                .as_artifact_creature();
        }
        _ => {
            scenario.add_spell_to_hand_from_oracle(
                P0,
                "Shock",
                true,
                "Shock deals 2 damage to any target.",
            );
        }
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    for _ in 0..16 {
        let waiting = runner.state().waiting_for.clone();
        if let WaitingFor::Priority { .. } = waiting {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = actions
            .iter()
            .find(|a| {
                matches!(a, GameAction::DecideOptionalEffect { accept } if *accept == discard.is_some())
            })
            .or_else(|| actions.iter().find(|a| format!("{a:?}").contains("Player(PlayerId(1))")))
            .or_else(|| actions.first())
            .cloned()
            .expect("a legal answer");
        runner.act(action).expect("answer the prompt");
    }
    20 - runner.state().players[1].life
}

/// CR 205.2a: X is the number of card types of the discarded card.
#[test]
fn mount_velus_manticore_deals_damage_equal_to_the_discarded_cards_types() {
    assert_eq!(
        manticore_damage(Some(true)),
        2,
        "artifact creature = 2 types"
    );
    assert_eq!(manticore_damage(Some(false)), 1, "instant = 1 type");
}

#[test]
fn without_discarding_the_manticore_deals_no_damage() {
    assert_eq!(manticore_damage(None), 0);
}

// ---------------------------------------------------------------------------
// Bane's Contingency — "Counter target spell. If that spell targets a
// commander you control, instead counter that spell, scry 2, then draw a
// card." (CR 115.9b + CR 608.2c)
// ---------------------------------------------------------------------------

const BANES_CONTINGENCY: &str = "Counter target spell. If that spell targets a commander you control, instead counter that spell, scry 2, then draw a card.";

#[test]
fn banes_contingency_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Bane's Contingency",
            &[],
            &["Instant"],
            &[],
            BANES_CONTINGENCY
        ),
        Vec::<String>::new()
    );
}

/// The opponent casts Shock at one of my creatures and I answer with Bane's
/// Contingency. Returns (shock countered, cards I drew, scry asked).
fn banes_contingency_vs_shock(at_commander: bool) -> (bool, usize, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for n in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Library card {n}"));
    }
    let commander = scenario
        .add_creature(P0, "My Commander", 3, 3)
        .commander()
        .id();
    let other = scenario.add_creature(P0, "Plain Bear", 2, 2).id();
    let shock = scenario
        .add_spell_to_hand_from_oracle(P1, "Shock", true, "Shock deals 2 damage to any target.")
        .with_mana_cost(free())
        .id();
    let banes = scenario
        .add_spell_to_hand_from_oracle(P0, "Bane's Contingency", true, BANES_CONTINGENCY)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    let hand_before = hand_size(&runner, P0) - 1;
    let target = if at_commander { commander } else { other };
    let mut shock_commit = runner.cast(shock).target_object(target).commit();
    let shock_stack_id = shock_commit.state().stack.back().unwrap().id;
    {
        let state = shock_commit.state_mut();
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    let mut banes_commit = shock_commit
        .cast(banes)
        .target_object(shock_stack_id)
        .commit();
    let mut scry_asked = false;
    for _ in 0..24 {
        let waiting = banes_commit.state().waiting_for.clone();
        if let WaitingFor::Priority { .. } = waiting {
            if banes_commit.state().stack.is_empty() {
                break;
            }
            banes_commit.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        if format!("{waiting:?}").starts_with("ScryChoice") {
            scry_asked = true;
        }
        let action = engine::ai_support::legal_actions(banes_commit.state())
            .into_iter()
            .next()
            .expect("a legal answer");
        banes_commit.act(action).expect("answer the prompt");
    }
    let state = banes_commit.state();
    let countered = state.objects[&shock].zone == Zone::Graveyard
        && state.objects[&target].zone == Zone::Battlefield
        && state.objects[&target].damage_marked == 0;
    let drew = state.players[0].hand.len() - hand_before;
    (countered, drew, scry_asked)
}

/// CR 115.9b: the spell targets my commander, so the bonus replaces the plain
/// counter.
#[test]
fn banes_contingency_scries_and_draws_when_the_spell_targets_my_commander() {
    assert_eq!(banes_contingency_vs_shock(true), (true, 1, true));
}

#[test]
fn banes_contingency_only_counters_when_the_spell_targets_another_creature() {
    assert_eq!(banes_contingency_vs_shock(false), (true, 0, false));
}

// ---------------------------------------------------------------------------
// Nahiri, the Unforgiving — "[+1]: Until your next turn, up to one target
// creature attacks a player each combat if able." (CR 508.1d + CR 508.1b)
// ---------------------------------------------------------------------------

const NAHIRI_THE_UNFORGIVING: &str = "Compleated ({R/W/P} can be paid with {R}, {W}, or 2 life. If life was paid, this planeswalker enters with two fewer loyalty counters.)\n[+1]: Until your next turn, up to one target creature attacks a player each combat if able.\n[+1]: Discard a card, then draw a card.\n[0]: Exile target creature or Equipment card with mana value less than Nahiri's loyalty from your graveyard. Create a token that's a copy of it. That token gains haste. Exile it at the beginning of the next end step.";
const NAHIRI_PLUS_ONE: &str =
    "Until your next turn, up to one target creature attacks a player each combat if able.";

#[test]
fn nahiri_the_unforgiving_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Nahiri, the Unforgiving",
            &["Compleated"],
            &["Legendary", "Planeswalker"],
            &["Nahiri"],
            NAHIRI_THE_UNFORGIVING
        ),
        Vec::<String>::new()
    );
}

#[derive(Clone, Copy)]
enum BearAttack {
    Nothing,
    Planeswalker,
    Player,
}

/// On the opponent's turn after P0's +1 (or without it), whether the engine
/// accepts the given attack declaration by the opponent's Bear while P0
/// controls a planeswalker.
fn nahiri_accepts(effect: bool, attack: BearAttack) -> bool {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P1, "Opponent Bear", 2, 2).id();
    let walker = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Practice Walker",
            "Practice",
            5,
            "[+1]: You gain 1 life.",
        )
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Nahiri Plus One", true, NAHIRI_PLUS_ONE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    if effect {
        runner.cast(spell).target_object(bear).resolve();
    }
    runner.advance_to_combat();
    assert!(
        format!("{:?}", runner.state().waiting_for).starts_with("DeclareAttackers"),
        "reach guard: P1 declares attackers, got {:?}",
        runner.state().waiting_for
    );
    let attacks = match attack {
        BearAttack::Nothing => vec![],
        BearAttack::Planeswalker => vec![(bear, AttackTarget::Planeswalker(walker))],
        BearAttack::Player => vec![(bear, AttackTarget::Player(P0))],
    };
    runner.declare_attackers(&attacks).is_ok()
}

/// CR 508.1d: the creature must attack, and attacking the planeswalker does
/// not satisfy "attacks a player".
#[test]
fn nahiri_plus_one_makes_the_creature_attack_a_player() {
    assert!(!nahiri_accepts(true, BearAttack::Nothing));
    assert!(!nahiri_accepts(true, BearAttack::Planeswalker));
    assert!(nahiri_accepts(true, BearAttack::Player));
}

#[test]
fn without_nahiri_the_creature_may_attack_anything_or_nothing() {
    assert!(nahiri_accepts(false, BearAttack::Nothing));
    assert!(nahiri_accepts(false, BearAttack::Planeswalker));
    assert!(nahiri_accepts(false, BearAttack::Player));
}

// ---------------------------------------------------------------------------
// O-Kagachi, Vengeful Kami — "Whenever O-Kagachi deals combat damage to a
// player, if that player attacked you during their last turn, exile target
// nonland permanent that player controls." (CR 508.6 + CR 603.4)
// ---------------------------------------------------------------------------

const O_KAGACHI: &str = "Flying, trample\nWhenever O-Kagachi deals combat damage to a player, if that player attacked you during their last turn, exile target nonland permanent that player controls.";

#[test]
fn o_kagachi_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "O-Kagachi, Vengeful Kami",
            &["Flying", "Trample"],
            &["Legendary", "Creature"],
            &["Dragon", "Spirit"],
            O_KAGACHI
        ),
        Vec::<String>::new()
    );
}

/// Whether the opponent's Relic is exiled after O-Kagachi connects, with the
/// opponent having attacked P0 (or not) during their last turn.
fn o_kagachi_exiles_the_relic(opponent_attacked_last_turn: bool) -> bool {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let kami = scenario
        .add_creature_from_oracle(P0, "O-Kagachi, Vengeful Kami", 6, 6, O_KAGACHI)
        .id();
    let relic = scenario
        .add_artifact_from_oracle(P1, "Opponent Relic", "{T}: You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    if opponent_attacked_last_turn {
        runner
            .state_mut()
            .attacked_defenders_last_turn
            .entry(P1)
            .or_default()
            .insert(P0);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(kami, AttackTarget::Player(P1))])
        .expect("O-Kagachi attacks P1");
    for _ in 0..40 {
        if runner.state().players[1].life < 20
            && runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && !format!("{:?}", runner.state().phase).contains("Damage")
        {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains("Object(ObjectId"))
            .or_else(|| {
                actions
                    .iter()
                    .find(|a| matches!(a, GameAction::PassPriority))
            })
            .or_else(|| actions.first())
            .cloned()
            .expect("a legal action");
        runner.act(action).expect("act");
    }
    assert_eq!(
        runner.state().players[1].life,
        14,
        "reach guard: the kami connected"
    );
    runner.state().objects[&relic].zone == Zone::Exile
}

/// CR 508.6: the damaged player attacked P0 during their last turn.
#[test]
fn o_kagachi_exiles_a_permanent_of_a_player_who_attacked_you() {
    assert!(o_kagachi_exiles_the_relic(true));
}

#[test]
fn o_kagachi_spares_a_player_who_did_not_attack_you() {
    assert!(!o_kagachi_exiles_the_relic(false));
}

// ---------------------------------------------------------------------------
// Curse of Bounty — "Whenever enchanted player is attacked, untap all nonland
// permanents you control. Each opponent attacking that player untaps all
// nonland permanents they control." (CR 508.6 + CR 102.2)
// ---------------------------------------------------------------------------

const CURSE_OF_BOUNTY: &str = "Enchant player\nWhenever enchanted player is attacked, untap all nonland permanents you control. Each opponent attacking that player untaps all nonland permanents they control.";

#[test]
fn curse_of_bounty_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Curse of Bounty",
            &["Enchant"],
            &["Enchantment"],
            &["Aura", "Curse"],
            CURSE_OF_BOUNTY
        ),
        Vec::<String>::new()
    );
}

/// Four players; P0's curse enchants P1 and P2 attacks P1. Returns whether the
/// tapped relic of (P0, P2, P3) is still tapped after the trigger resolves.
fn curse_of_bounty_relics_still_tapped() -> (bool, bool, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::player::PlayerId;
    const P2: PlayerId = PlayerId(2);
    const P3: PlayerId = PlayerId(3);
    let mut scenario = GameScenario::new_n_player(4, 42);
    scenario.at_phase(Phase::PreCombatMain);
    let curse = {
        let mut builder = scenario.add_creature(P0, "Curse of Bounty", 0, 0);
        builder.as_enchantment();
        builder.with_subtypes(vec!["Aura", "Curse"]);
        builder.from_oracle_text(CURSE_OF_BOUNTY);
        builder.id()
    };
    let attacker = scenario.add_creature(P2, "Attacking Bear", 2, 2).id();
    let relics: Vec<ObjectId> = [P0, P2, P3]
        .into_iter()
        .map(|p| {
            scenario
                .add_artifact_from_oracle(p, "Tapped Relic", "{T}: You gain 1 life.")
                .id()
        })
        .collect();
    for pid in 0..4 {
        for _ in 0..5 {
            scenario.add_card_to_library_top(PlayerId(pid), "Plains");
        }
    }
    let mut runner = scenario.build();
    for relic in &relics {
        runner.state_mut().objects.get_mut(relic).unwrap().tapped = true;
    }
    engine::game::effects::attach::attach_to_player(runner.state_mut(), curse, P1);
    engine::game::layers::evaluate_layers(runner.state_mut());
    engine::game::trigger_index::reindex_object_triggers(runner.state_mut(), curse);
    {
        let state = runner.state_mut();
        state.active_player = P2;
        state.priority_player = P2;
        state.waiting_for = WaitingFor::Priority { player: P2 };
    }
    for _ in 0..40 {
        if runner.waiting_for_kind() == "DeclareAttackers" {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass to combat");
    }
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("P2 attacks the enchanted player");
    runner.advance_until_stack_empty();
    let tapped = |id: ObjectId| runner.state().objects[&id].tapped;
    (tapped(relics[0]), tapped(relics[1]), tapped(relics[2]))
}

/// CR 508.6: P2 is attacking the enchanted player and untaps; P3 is not
/// attacking and keeps its relic tapped.
#[test]
fn curse_of_bounty_untaps_only_the_curse_controller_and_the_attackers() {
    assert_eq!(curse_of_bounty_relics_still_tapped(), (false, false, true));
}

// ---------------------------------------------------------------------------
// Mariposa Military Base — "You may have this land enter tapped. If you do,
// you get two rad counters." (CR 614.1c + CR 614.12 + CR 603.12)
// ---------------------------------------------------------------------------

const MARIPOSA_MILITARY_BASE: &str = "You may have this land enter tapped. If you do, you get two rad counters.\n{T}: Add {C}.\n{5}, {T}: Draw a card. This ability costs {1} less to activate for each rad counter you have.";

#[test]
fn mariposa_military_base_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Mariposa Military Base",
            &[],
            &["Land"],
            &[],
            MARIPOSA_MILITARY_BASE
        ),
        Vec::<String>::new()
    );
}

/// Plays the land and answers its entry choice. Returns (tapped, rad counters).
fn mariposa_enters(accept: bool) -> (bool, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let land = {
        let mut builder = scenario.add_land_to_hand(P0, "Mariposa Military Base");
        builder.from_oracle_text(MARIPOSA_MILITARY_BASE);
        builder.id()
    };
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("play the land");
    let mut asked = false;
    for _ in 0..8 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        asked = true;
        // Index 0 applies the optional replacement, index 1 is "Decline".
        runner
            .act(GameAction::ChooseReplacement {
                index: if accept { 0 } else { 1 },
            })
            .expect("answer the entry choice");
    }
    assert!(asked, "reach guard: the entry choice is offered");
    let tapped = runner.state().objects[&land].tapped;
    let rad =
        runner.state().players[0].player_counter(&engine::types::player::PlayerCounterKind::Rad);
    (tapped, rad)
}

/// CR 614.12: accepting taps the land and gives two rad counters.
#[test]
fn mariposa_entering_tapped_gives_two_rad_counters() {
    assert_eq!(mariposa_enters(true), (true, 2));
}

#[test]
fn mariposa_entering_untapped_gives_none() {
    assert_eq!(mariposa_enters(false), (false, 0));
}
