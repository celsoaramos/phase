//! Cartas da fila de cobertura do motor (sessão manual de 13/12/2026, 21h30–23h30).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

#[allow(dead_code)]
fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

#[allow(dead_code)]
fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    gaps_with_keywords(name, types, &[], oracle)
}

/// `gaps` for a card with printed keywords ("Reach"), which the card data lists
/// apart from the rules text.
fn gaps_with_keywords(name: &str, types: &[&str], printed: &[&str], oracle: &str) -> Vec<String> {
    use engine::types::keywords::Keyword;
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let printed: Vec<String> = printed.iter().map(|k| k.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &printed, &types, &[]);
    let mut keywords: Vec<Keyword> = printed
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

// ---------------------------------------------------------------- Risona, Asari Commander

const RISONA: &str = "Haste\nWhenever Risona deals combat damage to a player, if it doesn't have an indestructible counter on it, put an indestructible counter on it.\nWhenever combat damage is dealt to you, remove an indestructible counter from Risona.";

fn indestructible_counters(runner: &GameRunner, id: engine::types::identifiers::ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .iter()
        .filter(|(kind, _)| {
            format!("{kind:?}")
                .to_lowercase()
                .contains("indestructible")
        })
        .map(|(_, n)| *n)
        .sum()
}

/// Risona (P0) attacks P1 unblocked, starting with `preset` indestructible
/// counters. Returns the counters after combat damage.
fn risona_after_hitting(preset: u32) -> u32 {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let risona = scenario
        .add_creature_from_oracle(P0, "Risona, Asari Commander", 3, 3, RISONA)
        .id();
    if preset > 0 {
        let kind = engine::types::parse_counter_type("indestructible");
        scenario.with_counter(risona, kind, preset);
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(risona, AttackTarget::Player(P1))])
        .expect("attack");
    runner.combat_damage();
    runner.advance_until_stack_empty();
    assert_eq!(runner.life(P1), 17, "Risona hit for 3");
    indestructible_counters(&runner, risona)
}

#[test]
fn risona_gets_one_indestructible_counter_from_combat_damage() {
    assert_eq!(risona_after_hitting(0), 1);
    // The intervening "if": it already has one, so it gets no second counter.
    assert_eq!(risona_after_hitting(1), 1);
}

/// P1 attacks P0 with a 2/2; `block` decides whether P0's other creature blocks
/// it. Risona (P0) starts with one indestructible counter. Returns the counters
/// on Risona after combat damage.
fn risona_after_being_attacked(block: bool) -> u32 {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let risona = scenario
        .add_creature_from_oracle(P0, "Risona, Asari Commander", 3, 3, RISONA)
        .id();
    let wall = scenario.add_creature(P0, "Wall", 0, 5).id();
    let attacker = scenario.add_creature(P1, "Raider", 2, 2).id();
    let kind = engine::types::parse_counter_type("indestructible");
    scenario.with_counter(risona, kind, 1);
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P0))])
        .expect("attack");
    for _ in 0..32 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
        }
    }
    let assignments = if block {
        vec![(wall, attacker)]
    } else {
        vec![]
    };
    runner
        .act(GameAction::DeclareBlockers { assignments })
        .expect("block");
    runner.combat_damage();
    runner.advance_until_stack_empty();
    assert_eq!(runner.life(P0), if block { 20 } else { 18 });
    indestructible_counters(&runner, risona)
}

#[test]
fn risona_loses_the_counter_when_combat_damage_is_dealt_to_you() {
    assert_eq!(risona_after_being_attacked(false), 0);
    assert_eq!(risona_after_being_attacked(true), 1);
}

#[test]
fn risona_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords("Risona, Asari Commander", &["Creature"], &["Haste"], RISONA),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Pack Attack

const PACK_ATTACK: &str = "Attacking creatures get +X/+0 until end of turn, where X is the number of players being attacked.\nDraw a card.";

/// Four players; P0 attacks `targets` with one 1/1 each and keeps a 1/1 home,
/// then casts Pack Attack. Returns (attacker power, home creature power, hand
/// delta).
fn pack_attack(targets: &[PlayerId]) -> (i32, i32, i64) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new_n_player(4, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let attackers: Vec<_> = targets
        .iter()
        .enumerate()
        .map(|(i, _)| scenario.add_creature(P0, &format!("Wolf {i}"), 1, 1).id())
        .collect();
    let home = scenario.add_creature(P0, "Homebody", 1, 1).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Pack Attack", true, PACK_ATTACK)
        .id();
    scenario.with_library_top(P0, &["Island", "Island"]);
    let mut runner = scenario.build();
    runner.advance_to_combat();
    let attacks: Vec<_> = attackers
        .iter()
        .zip(targets)
        .map(|(a, p)| (*a, AttackTarget::Player(*p)))
        .collect();
    runner.declare_attackers(&attacks).expect("attack");
    for _ in 0..8 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    let hand_before = runner.state().players[0].hand.len() as i64;
    runner.cast(spell).free_cast().resolve();
    let state = runner.state();
    (
        state.objects[&attackers[0]].power.unwrap_or_default(),
        state.objects[&home].power.unwrap_or_default(),
        state.players[0].hand.len() as i64 - hand_before,
    )
}

#[test]
fn pack_attack_counts_the_players_being_attacked() {
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    // The spell leaves the hand and draws one: net 0.
    assert_eq!(pack_attack(&[P1, p2, p3]), (4, 1, 0));
    assert_eq!(pack_attack(&[P1, P1]), (2, 1, 0));
}

#[test]
fn pack_attack_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Pack Attack", &["Instant"], PACK_ATTACK),
        Vec::<String>::new()
    );
}

/// Answers every pending prompt, preferring an action that names `pick`.
fn answer_prompts_picking(runner: &mut GameRunner, pick: engine::types::identifiers::ObjectId) {
    for _ in 0..16 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") && runner.state().stack.is_empty() {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let want = format!("{pick:?}");
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains(&want))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = action else { break };
        runner.act(action).expect("answer the prompt");
    }
}

/// Makes `player` the active player with priority in the current step.
fn hand_turn_to(runner: &mut GameRunner, player: PlayerId) {
    let state = runner.state_mut();
    state.active_player = player;
    state.priority_player = player;
    state.waiting_for = engine::types::game_state::WaitingFor::Priority { player };
}

fn play_land(runner: &mut GameRunner, land: engine::types::identifiers::ObjectId) {
    use engine::types::actions::GameAction;
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the land is playable");
    runner.advance_until_stack_empty();
}

// ---------------------------------------------------------------- Invader Parasite

const INVADER_PARASITE: &str = "Imprint — When this creature enters, exile target land.\nWhenever a land an opponent controls with the same name as the exiled card enters, this creature deals 2 damage to that player.";

/// P0 casts the Parasite, exiling P1's Forest. Then `who` plays a land named
/// `land`. Returns (whether the Forest left, P1 life, P0 life).
fn invader_parasite(who: PlayerId, land: &str) -> (bool, i32, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let forest = scenario.add_basic_land(P1, engine::types::mana::ManaColor::Green);
    let parasite = scenario
        .add_creature_to_hand_from_oracle(P0, "Invader Parasite", 3, 2, INVADER_PARASITE)
        .id();
    let new_land = scenario.add_land_to_hand(who, land).id();
    let mut runner = scenario.build();
    runner.cast(parasite).free_cast().resolve();
    answer_prompts_picking(&mut runner, forest);
    runner.advance_until_stack_empty();
    let forest_gone = !runner.state().battlefield.contains(&forest);
    if who == P1 {
        hand_turn_to(&mut runner, P1);
    }
    play_land(&mut runner, new_land);
    answer_prompts_picking(&mut runner, new_land);
    runner.advance_until_stack_empty();
    (forest_gone, runner.life(P1), runner.life(P0))
}

#[test]
fn invader_parasite_punishes_the_opponent_for_the_imprinted_land_name() {
    assert_eq!(invader_parasite(P1, "Forest"), (true, 18, 20));
    assert_eq!(invader_parasite(P1, "Island"), (true, 20, 20));
    // "an opponent controls": its controller's own Forest does nothing.
    assert_eq!(invader_parasite(P0, "Forest"), (true, 20, 20));
}

#[test]
fn invader_parasite_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Invader Parasite", &["Creature"], INVADER_PARASITE),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Temur War Shaman

const TEMUR_WAR_SHAMAN: &str = "When this creature enters, manifest the top card of your library. (Put that card onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)\nWhenever a permanent you control is turned face up, if it's a creature, you may have it fight target creature you don't control.";

/// The Shaman manifests a 5/5 Ogre (mana cost {0}); P0 turns it face up and
/// `accept`s the fight with P1's 3/3. Returns (Ogre damage, victim alive).
fn temur_war_shaman(accept: bool) -> (u32, bool) {
    use engine::types::actions::GameAction;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Victim", 3, 3).id();
    let shaman = scenario
        .add_creature_to_hand_from_oracle(P0, "Temur War Shaman", 4, 5, TEMUR_WAR_SHAMAN)
        .id();
    let ogre = scenario
        .add_spell_to_library_top(P0, "Ogre", false)
        .as_creature()
        .with_mana_cost(engine::types::mana::ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    {
        let o = runner.state_mut().objects.get_mut(&ogre).unwrap();
        o.power = Some(5);
        o.toughness = Some(5);
        o.base_power = Some(5);
        o.base_toughness = Some(5);
    }
    runner.cast(shaman).free_cast().resolve();
    runner.advance_until_stack_empty();
    assert!(
        runner.state().battlefield.contains(&ogre),
        "the Ogre was manifested"
    );
    assert_eq!(
        runner.state().objects[&ogre].power,
        Some(2),
        "face down it is a 2/2"
    );
    runner
        .act(GameAction::TurnFaceUp {
            object_id: ogre,
            x: 0,
        })
        .expect("turn the Ogre face up");
    for _ in 0..16 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") && runner.state().stack.is_empty() {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let victim_s = format!("{victim:?}");
        let pick = if waiting.contains("Optional") || waiting.contains("accept") {
            actions
                .iter()
                .find(|a| format!("{a:?}").contains(if accept { "true" } else { "false" }))
                .cloned()
        } else {
            actions
                .iter()
                .find(|a| format!("{a:?}").contains(&victim_s))
                .cloned()
        }
        .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer");
    }
    runner.advance_until_stack_empty();
    let state = runner.state();
    (
        state.objects[&ogre].damage_marked,
        state.battlefield.contains(&victim),
    )
}

#[test]
fn temur_war_shaman_lets_the_turned_up_creature_fight() {
    assert_eq!(temur_war_shaman(true), (3, false));
    assert_eq!(temur_war_shaman(false), (0, true));
}

#[test]
fn temur_war_shaman_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Temur War Shaman", &["Creature"], TEMUR_WAR_SHAMAN),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Ichor Aberration

const ICHOR_ABERRATION: &str = "Flying, Defender\nAs long as this creature's power is 7 or greater, it can attack as though it didn't have defender.\nWhenever you proliferate, if Ichor Aberration is in your graveyard or on the battlefield, it perpetually gets +1/+1. You may cast it from your graveyard this turn.";

/// Ichor Aberration sits in P0's `zone`; P0 casts a plain "Proliferate." spell
/// (with a countered creature around to proliferate). Returns whether P0 may
/// then cast Ichor, and its power once cast (0 when it can't be).
fn ichor_after_proliferate(zone: engine::types::zones::Zone) -> (bool, i32) {
    use engine::types::actions::GameAction;
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ichor = match zone {
        Zone::Graveyard => scenario
            .add_creature_to_graveyard(P0, "Ichor Aberration", 3, 3)
            .from_oracle_text(ICHOR_ABERRATION)
            .with_mana_cost(engine::types::mana::ManaCost::generic(0))
            .id(),
        _ => scenario
            .add_creature_to_hand_from_oracle(P0, "Ichor Aberration", 3, 3, ICHOR_ABERRATION)
            .with_mana_cost(engine::types::mana::ManaCost::generic(0))
            .id(),
    };
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Proliferation", true, "Proliferate.")
        .id();
    let pet = scenario.add_creature(P0, "Pet", 1, 1).id();
    scenario.with_counter(pet, engine::types::counter::CounterType::Plus1Plus1, 1);
    let mut runner = scenario.build();
    if zone == Zone::Library {
        let state = runner.state_mut();
        state.players[0].hand.retain(|id| *id != ichor);
        state.players[0].library.push_front(ichor);
        state.objects.get_mut(&ichor).unwrap().zone = Zone::Library;
    }
    runner.cast(spell).free_cast().resolve();
    answer_prompts_picking(&mut runner, pet);
    runner.advance_until_stack_empty();
    let castable = engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == ichor));
    if !castable {
        return (false, 0);
    }
    runner.cast(ichor).resolve();
    runner.advance_until_stack_empty();
    assert!(runner.state().battlefield.contains(&ichor));
    (
        true,
        runner.state().objects[&ichor].power.unwrap_or_default(),
    )
}

#[test]
fn ichor_aberration_grows_and_returns_when_you_proliferate() {
    use engine::types::zones::Zone;
    assert_eq!(ichor_after_proliferate(Zone::Graveyard), (true, 4));
    // Out of the graveyard and off the battlefield, nothing happens.
    assert_eq!(ichor_after_proliferate(Zone::Library), (false, 0));
}

/// Without a proliferate, a graveyard Ichor Aberration can't be cast.
#[test]
fn ichor_aberration_is_not_castable_from_the_graveyard_by_default() {
    use engine::types::actions::GameAction;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ichor = scenario
        .add_creature_to_graveyard(P0, "Ichor Aberration", 3, 3)
        .from_oracle_text(ICHOR_ABERRATION)
        .with_mana_cost(engine::types::mana::ManaCost::generic(0))
        .id();
    let runner = scenario.build();
    assert!(!engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == ichor)));
}

/// Ichor Aberration on the battlefield with `counters` +1/+1 counters: may it attack?
fn ichor_can_attack(counters: u32) -> bool {
    use engine::game::combat::AttackTarget;
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ichor = scenario
        .add_creature_from_oracle(P0, "Ichor Aberration", 3, 3, ICHOR_ABERRATION)
        .id();
    if counters > 0 {
        scenario.with_counter(ichor, CounterType::Plus1Plus1, counters);
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(ichor, AttackTarget::Player(P1))])
        .is_ok()
}

#[test]
fn ichor_aberration_attacks_only_at_seven_power() {
    assert!(ichor_can_attack(4));
    assert!(!ichor_can_attack(3));
}

#[test]
fn ichor_aberration_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Ichor Aberration",
            &["Creature"],
            &["Flying", "Defender"],
            ICHOR_ABERRATION
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Skyclave Shade

const SKYCLAVE_SHADE: &str = "Kicker {2}{B}\nThis creature can't block.\nIf this creature was kicked, it enters with two +1/+1 counters on it.\nLandfall — Whenever a land you control enters, if this card is in your graveyard and it's your turn, you may cast it from your graveyard this turn.";

/// The Shade is in P0's graveyard; on P0's turn, P0 plays a land when
/// `play_land_first` and accepts the trigger. Returns whether P0 may then cast the
/// Shade.
fn skyclave_castable_after_landfall(play_land_first: bool) -> bool {
    use engine::types::actions::GameAction;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let shade = scenario
        .add_creature_to_graveyard(P0, "Skyclave Shade", 3, 1)
        .from_oracle_text(SKYCLAVE_SHADE)
        .with_mana_cost(engine::types::mana::ManaCost::generic(0))
        .id();
    let land = scenario.add_land_to_hand(P0, "Swamp").id();
    let mut runner = scenario.build();
    if play_land_first {
        let card_id = runner.state().objects[&land].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: land,
                card_id,
            })
            .expect("play the land");
        for _ in 0..16 {
            let waiting = format!("{:?}", runner.state().waiting_for);
            if waiting.starts_with("Priority") && runner.state().stack.is_empty() {
                break;
            }
            let actions = engine::ai_support::legal_actions(runner.state());
            let action = actions
                .iter()
                .find(|a| format!("{a:?}").contains("true"))
                .cloned()
                .or_else(|| actions.into_iter().next());
            let Some(action) = action else { break };
            runner.act(action).expect("answer");
        }
    }
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == shade))
}

#[test]
fn skyclave_shade_is_castable_from_the_graveyard_after_landfall() {
    assert!(skyclave_castable_after_landfall(true));
    assert!(!skyclave_castable_after_landfall(false));
}

// ------------------------------------- Cloister Gargoyle / Nadaar (completed a dungeon)

const CLOISTER_GARGOYLE: &str = "When this creature enters, venture into the dungeon. (Enter the first room or advance to the next room.)\nAs long as you've completed a dungeon, this creature gets +3/+0 and has flying.";
const NADAAR: &str = "Vigilance\nWhenever Nadaar enters or attacks, venture into the dungeon. (Enter the first room or advance to the next room.)\nOther creatures you control get +1/+1 as long as you've completed a dungeon.";

/// Puts P0's venture marker in Lost Mine of Phandelver's Storeroom (room 3,
/// whose only exit is the last room) and, when `finish`, casts a plain "Venture
/// into the dungeon." spell, which completes the dungeon. Returns the runner.
fn complete_lost_mine(scenario: GameScenario, finish: bool) -> GameRunner {
    let mut scenario = scenario;
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Delve Deeper", false, "Venture into the dungeon.")
        .id();
    scenario.with_library_top(P0, &["Island", "Island", "Island"]);
    let mut runner = scenario.build();
    runner.state_mut().dungeon_progress.insert(
        P0,
        engine::game::dungeon::DungeonProgress {
            current_dungeon: Some(engine::game::dungeon::DungeonId::LostMineOfPhandelver),
            current_room: 3,
            completed: Default::default(),
        },
    );
    if finish {
        runner.cast(spell).free_cast().resolve();
        answer_prompts(&mut runner);
        runner.advance_until_stack_empty();
        assert!(
            !runner.state().dungeon_progress[&P0].completed.is_empty(),
            "the dungeon was completed"
        );
    }
    runner
}

fn has_flying(runner: &GameRunner, id: engine::types::identifiers::ObjectId) -> bool {
    runner.state().objects[&id]
        .keywords
        .iter()
        .any(|k| matches!(k, engine::types::keywords::Keyword::Flying))
}

#[test]
fn cloister_gargoyle_grows_and_flies_once_you_complete_a_dungeon() {
    for finish in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let gargoyle = scenario
            .add_creature_from_oracle(P0, "Cloister Gargoyle", 0, 4, CLOISTER_GARGOYLE)
            .id();
        let runner = complete_lost_mine(scenario, finish);
        let power = runner.state().objects[&gargoyle].power;
        assert_eq!(
            (power, has_flying(&runner, gargoyle)),
            if finish {
                (Some(3), true)
            } else {
                (Some(0), false)
            }
        );
    }
}

#[test]
fn nadaar_pumps_your_other_creatures_once_you_complete_a_dungeon() {
    for finish in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let nadaar = scenario
            .add_creature_from_oracle(P0, "Nadaar, Selfless Paladin", 3, 3, NADAAR)
            .id();
        let mine = scenario.add_creature(P0, "Squire", 1, 1).id();
        let theirs = scenario.add_creature(P1, "Rival", 1, 1).id();
        let runner = complete_lost_mine(scenario, finish);
        let p = |id| runner.state().objects[&id].power.unwrap_or_default();
        assert_eq!(
            (p(nadaar), p(mine), p(theirs)),
            if finish { (3, 2, 1) } else { (3, 1, 1) }
        );
    }
}

#[test]
fn completed_a_dungeon_cards_have_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Cloister Gargoyle",
            &["Artifact", "Creature"],
            CLOISTER_GARGOYLE
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps_with_keywords(
            "Nadaar, Selfless Paladin",
            &["Legendary", "Creature"],
            &["Vigilance"],
            NADAAR
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Rilsa Rael, Kingpin

const RILSA_RAEL: &str = "Deathtouch\nWhen Rilsa Rael enters, you take the initiative.\nWhenever you attack, target attacking creature gains deathtouch until end of turn. If you've completed a dungeon, that creature also gets +5/+0 and gains first strike and menace until end of turn.";

/// P0 controls Rilsa and attacks with a 2/2; `completed` gives P0 a finished
/// dungeon. Returns (attacker power, deathtouch, first strike, menace).
fn rilsa_attack(completed: bool) -> (i32, bool, bool, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Rilsa Rael, Kingpin", 2, 2, RILSA_RAEL);
    let raider = scenario.add_creature(P0, "Raider", 2, 2).id();
    let mut runner = scenario.build();
    if completed {
        let mut progress = engine::game::dungeon::DungeonProgress::default();
        progress
            .completed
            .insert(engine::game::dungeon::DungeonId::LostMineOfPhandelver);
        runner.state_mut().dungeon_progress.insert(P0, progress);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(raider, AttackTarget::Player(P1))])
        .expect("attack");
    answer_prompts_picking(&mut runner, raider);
    runner.advance_until_stack_empty();
    let o = &runner.state().objects[&raider];
    let has = |k: fn(&Keyword) -> bool| o.keywords.iter().any(k);
    (
        o.power.unwrap_or_default(),
        has(|k| matches!(k, Keyword::Deathtouch)),
        has(|k| matches!(k, Keyword::FirstStrike)),
        has(|k| matches!(k, Keyword::Menace)),
    )
}

#[test]
fn rilsa_rael_adds_the_dungeon_bonus_only_after_a_completed_dungeon() {
    assert_eq!(rilsa_attack(false), (2, true, false, false));
    assert_eq!(rilsa_attack(true), (7, true, true, true));
}

#[test]
fn rilsa_rael_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Rilsa Rael, Kingpin",
            &["Legendary", "Creature"],
            &["Deathtouch"],
            RILSA_RAEL
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Umbris, Fear Manifest

const UMBRIS: &str = "Umbris gets +1/+1 for each card your opponents own in exile.\nWhenever Umbris or another Nightmare or Horror you control enters, target opponent exiles cards from the top of their library until they exile a land card.";

/// Umbris (P0, 1/1) with `theirs` P1-owned and `mine` P0-owned cards in exile.
fn umbris_power(theirs: usize, mine: usize) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let umbris = scenario
        .add_creature_from_oracle(P0, "Umbris, Fear Manifest", 1, 1, UMBRIS)
        .id();
    for i in 0..theirs {
        scenario.add_land_to_exile(P1, &format!("Their Land {i}"));
    }
    for i in 0..mine {
        scenario.add_land_to_exile(P0, &format!("My Land {i}"));
    }
    let mut runner = scenario.build();
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&umbris].power.unwrap_or_default()
}

#[test]
fn umbris_counts_only_cards_your_opponents_own_in_exile() {
    assert_eq!(umbris_power(2, 1), 3);
    assert_eq!(umbris_power(0, 3), 1);
}

#[test]
fn umbris_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Umbris, Fear Manifest",
            &["Legendary", "Creature", "Nightmare", "Horror"],
            UMBRIS
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Gideon, Champion of Justice

const GIDEON_CHAMPION: &str = "[+1]: Put a loyalty counter on Gideon for each creature target opponent controls.\n[0]: Until end of turn, Gideon becomes a Human Soldier creature with power and toughness each equal to the number of loyalty counters on him and gains indestructible. He's still a planeswalker. Prevent all damage that would be dealt to him this turn.\n[−15]: Exile all other permanents.";

fn loyalty(runner: &GameRunner, id: engine::types::identifiers::ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&engine::types::counter::CounterType::Loyalty)
        .copied()
        .unwrap_or_default()
}

#[test]
fn gideon_champion_zero_makes_a_creature_as_big_as_his_loyalty() {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let gideon = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Gideon, Champion of Justice",
            "Gideon",
            6,
            GIDEON_CHAMPION,
        )
        .id();
    let mut runner = scenario.build();
    assert_eq!(runner.state().objects[&gideon].power, None);
    runner.activate(gideon, 1).resolve();
    runner.advance_until_stack_empty();
    let o = &runner.state().objects[&gideon];
    assert_eq!((o.power, o.toughness), (Some(6), Some(6)));
    assert!(o
        .keywords
        .iter()
        .any(|k| matches!(k, Keyword::Indestructible)));
}

#[test]
fn gideon_champion_plus_one_counts_the_target_opponents_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let gideon = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Gideon, Champion of Justice",
            "Gideon",
            4,
            GIDEON_CHAMPION,
        )
        .id();
    for i in 0..3 {
        scenario.add_creature(P1, &format!("Rival {i}"), 1, 1);
    }
    scenario.add_creature(P0, "Ally", 1, 1);
    let mut runner = scenario.build();
    runner.activate(gideon, 0).target_player(P1).resolve();
    runner.advance_until_stack_empty();
    // 4 + 1 (the cost) + 3 (P1's creatures; P0's own creature does not count).
    assert_eq!(loyalty(&runner, gideon), 8);
}

#[test]
fn gideon_champion_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Gideon, Champion of Justice",
            &["Legendary", "Planeswalker", "Gideon"],
            GIDEON_CHAMPION
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Clowning Around

const CLOWNING_AROUND: &str = "Create two 1/1 white Clown Robot artifact creature tokens, then roll a six-sided die. If the result is equal to or less than the number of Robots you control, create a 1/1 white Clown Robot artifact creature token.";

/// P0 controls `robots` Robots and casts Clowning Around with RNG `seed`.
/// Returns (Clown Robots created, die result, Robots controlled after the first two).
fn clowning_around(robots: usize, seed: u64) -> (usize, u8, usize) {
    let mut scenario = GameScenario::new_n_player(2, seed);
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..robots {
        scenario
            .add_creature(P0, &format!("Robot {i}"), 1, 1)
            .with_subtypes(vec!["Robot"]);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Clowning Around", false, CLOWNING_AROUND)
        .id();
    let mut runner = scenario.build();
    let out = runner.cast(spell).free_cast().resolve();
    runner.advance_until_stack_empty();
    let roll = out
        .events()
        .iter()
        .find_map(|e| match e {
            engine::types::events::GameEvent::DieRolled { result, .. } => *result,
            _ => None,
        })
        .expect("a die was rolled");
    let state = runner.state();
    let clowns = state
        .battlefield
        .iter()
        .filter(|id| state.objects[id].name.contains("Clown Robot"))
        .count();
    (clowns, roll, robots + 2)
}

#[test]
fn clowning_around_compares_the_roll_with_your_robot_count() {
    // Six Robots after the first two: every result is at most 6.
    for seed in 1..4 {
        assert_eq!(clowning_around(4, seed).0, 3);
    }
    // Two Robots: the third Clown only on a 1 or 2.
    let mut saw = [false, false];
    for seed in 1..40 {
        let (clowns, roll, robots) = clowning_around(0, seed);
        let third = roll as usize <= robots;
        assert_eq!(clowns, if third { 3 } else { 2 }, "roll {roll}");
        saw[third as usize] = true;
    }
    assert_eq!(saw, [true, true], "both outcomes happened");
}

#[test]
fn clowning_around_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Clowning Around", &["Sorcery"], CLOWNING_AROUND),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Bebop & Rocksteady

const BEBOP_AND_ROCKSTEADY: &str =
    "Whenever Bebop & Rocksteady attack or block, sacrifice a permanent unless you discard a card.";

/// P1 attacks P0 with a 2/2; Bebop & Rocksteady (P0) blocks it when `block`.
/// P0 holds one card and answers every prompt by discarding. Returns (P0 hand
/// size, P0 permanents).
fn bebop_blocks(block: bool) -> (usize, usize) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bebop = scenario
        .add_creature_from_oracle(P0, "Bebop & Rocksteady", 7, 5, BEBOP_AND_ROCKSTEADY)
        .id();
    let attacker = scenario.add_creature(P1, "Raider", 2, 2).id();
    scenario.with_cards_in_hand(P0, &["Island"]);
    let mut runner = scenario.build();
    hand_turn_to(&mut runner, P1);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P0))])
        .expect("attack");
    for _ in 0..32 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
        }
    }
    let assignments = if block {
        vec![(bebop, attacker)]
    } else {
        vec![]
    };
    runner
        .act(GameAction::DeclareBlockers { assignments })
        .expect("block");
    for _ in 0..16 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") && runner.state().stack.is_empty() {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = actions
            .iter()
            .find(|a| {
                let s = format!("{a:?}");
                s.contains("true") || s.contains("Discard")
            })
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = action else { break };
        runner.act(action).expect("answer");
    }
    runner.advance_until_stack_empty();
    let state = runner.state();
    (
        state.players[0].hand.len(),
        state
            .battlefield
            .iter()
            .filter(|id| state.objects[id].controller == P0)
            .count(),
    )
}

#[test]
fn bebop_and_rocksteady_trigger_when_they_block() {
    // Blocking: the card is discarded instead of a permanent being sacrificed.
    assert_eq!(bebop_blocks(true), (0, 1));
    assert_eq!(bebop_blocks(false), (1, 1));
}

#[test]
fn bebop_and_rocksteady_have_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Bebop & Rocksteady",
            &["Legendary", "Creature", "Boar", "Rhino", "Mutant"],
            BEBOP_AND_ROCKSTEADY
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Vengeful Pharaoh

const VENGEFUL_PHARAOH: &str = "Deathtouch (Any amount of damage this deals to a creature is enough to destroy it.)\nWhenever combat damage is dealt to you or a planeswalker you control, if this card is in your graveyard, destroy target attacking creature, then put this card on top of your library.";

#[derive(Clone, Copy, PartialEq)]
enum PharaohCase {
    HitsYou,
    HitsYourPlaneswalker,
    Blocked,
}

/// Vengeful Pharaoh in P0's graveyard; P1 attacks with a 2/2 per `case`.
/// Returns (attacker destroyed, Pharaoh on top of P0's library).
fn vengeful_pharaoh(case: PharaohCase) -> (bool, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let pharaoh = scenario
        .add_creature_to_graveyard(P0, "Vengeful Pharaoh", 5, 4)
        .from_oracle_text(VENGEFUL_PHARAOH)
        .id();
    let walker = scenario
        .add_planeswalker_from_oracle(P0, "Probe Walker", "Probe", 5, "[+1]: You gain 1 life.")
        .id();
    let wall = scenario.add_creature(P0, "Wall", 0, 5).id();
    let raider = scenario.add_creature(P1, "Raider", 2, 2).id();
    let mut runner = scenario.build();
    hand_turn_to(&mut runner, P1);
    runner.advance_to_combat();
    let target = if case == PharaohCase::HitsYourPlaneswalker {
        AttackTarget::Planeswalker(walker)
    } else {
        AttackTarget::Player(P0)
    };
    runner
        .declare_attackers(&[(raider, target)])
        .expect("attack");
    for _ in 0..32 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
        }
    }
    let assignments = if case == PharaohCase::Blocked {
        vec![(wall, raider)]
    } else {
        vec![]
    };
    runner
        .act(GameAction::DeclareBlockers { assignments })
        .expect("block");
    for _ in 0..24 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") && runner.state().stack.is_empty() {
            if matches!(
                runner.state().phase,
                Phase::EndCombat | Phase::PostCombatMain
            ) {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let want = format!("{raider:?}");
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains(&want))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = action else { break };
        runner.act(action).expect("answer");
    }
    runner.advance_until_stack_empty();
    let state = runner.state();
    (
        !state.battlefield.contains(&raider),
        state.players[0].library.front() == Some(&pharaoh),
    )
}

#[test]
fn vengeful_pharaoh_answers_combat_damage_to_you_or_your_planeswalker() {
    assert_eq!(vengeful_pharaoh(PharaohCase::HitsYou), (true, true));
    assert_eq!(
        vengeful_pharaoh(PharaohCase::HitsYourPlaneswalker),
        (true, true)
    );
    assert_eq!(vengeful_pharaoh(PharaohCase::Blocked), (false, false));
}

#[test]
fn vengeful_pharaoh_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Vengeful Pharaoh",
            &["Creature", "Zombie"],
            &["Deathtouch"],
            VENGEFUL_PHARAOH
        ),
        Vec::<String>::new()
    );
}
