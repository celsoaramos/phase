//! Faixa C cobertura (mec41): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use std::collections::VecDeque;

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

/// Coverage gaps of the face assembled from the Oracle text.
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

// --- CR 601.2c + CR 115.1a + CR 115.1c targeting restrictions ---

/// The protected creature, on P1's side of the table.
struct Protected {
    name: &'static str,
    oracle: &'static str,
    power: i32,
    toughness: i32,
}

#[derive(Clone, Copy)]
enum Kind {
    Spell,
    Ability,
}

/// Can `caster`'s "Destroy target creature." — a spell, or a `{T}` ability of
/// an artifact — of `color` (colorless when `None`) target the protected
/// creature? Two plain creatures of P1 keep the target prompt open.
fn targetable(
    protected: &Protected,
    caster: PlayerId,
    kind: Kind,
    color: Option<ManaColor>,
) -> bool {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let guarded = sc
        .add_creature_from_oracle(
            P1,
            protected.name,
            protected.power,
            protected.toughness,
            protected.oracle,
        )
        .id();
    sc.add_creature(P1, "Bear A", 2, 2);
    sc.add_creature(P1, "Bear B", 2, 2);
    let colors: Vec<ManaColor> = color.into_iter().collect();
    // The caster holds priority in its own main phase.
    let give_priority = |runner: &mut engine::game::scenario::GameRunner| {
        if caster != P0 {
            runner.state_mut().active_player = caster;
            runner.state_mut().priority_player = caster;
            runner.state_mut().waiting_for = WaitingFor::Priority { player: caster };
        }
    };
    let mut runner = match kind {
        Kind::Ability => {
            let rod = sc
                .add_artifact_from_oracle(caster, "Rod", "{T}: Destroy target creature.")
                .with_color(colors)
                .id();
            let mut runner = sc.build();
            give_priority(&mut runner);
            runner
                .act(GameAction::ActivateAbility {
                    source_id: rod,
                    ability_index: 0,
                    payment_mode: CastPaymentMode::Auto,
                })
                .expect("the ability is activated");
            runner
        }
        Kind::Spell => {
            let spell = sc
                .add_spell_to_hand_from_oracle(caster, "Doom", true, "Destroy target creature.")
                .with_mana_cost(ManaCost::generic(0))
                .with_color(colors)
                .id();
            let mut runner = sc.build();
            give_priority(&mut runner);
            let card_id = runner.state().objects[&spell].card_id;
            runner
                .act(GameAction::CastSpell {
                    object_id: spell,
                    card_id,
                    targets: vec![],
                    payment_mode: CastPaymentMode::Auto,
                })
                .expect("the cast is announced");
            runner
        }
    };
    let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone()
    else {
        panic!(
            "a target is asked for, got {:?}",
            runner.state().waiting_for
        );
    };
    let _ = &mut runner;
    let legal = &target_slots[0].legal_targets;
    assert!(
        legal.len() >= 2,
        "the plain creatures stay targetable: {legal:?}"
    );
    legal.contains(&TargetRef::Object(guarded))
}

const SHANNA: Protected = Protected {
    name: "Shanna, Sisay's Legacy",
    oracle: "Shanna can't be the target of abilities your opponents control.\nShanna gets +1/+1 for each creature you control.",
    power: 0,
    toughness: 0,
};

/// CR 601.2c + CR 115.1c: an opponent's ability can't target Shanna; an
/// opponent's spell can.
#[test]
fn shanna_cant_be_targeted_by_opponents_abilities() {
    assert!(!targetable(&SHANNA, P0, Kind::Ability, None));
    assert!(targetable(&SHANNA, P0, Kind::Spell, Some(ManaColor::Black)));
}

/// Control: her controller's own ability can target her.
#[test]
fn shanna_can_be_targeted_by_her_controllers_abilities() {
    assert!(targetable(&SHANNA, P1, Kind::Ability, None));
}

#[test]
fn shanna_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            SHANNA.name,
            &[],
            &["Legendary", "Creature"],
            &["Human", "Warrior"],
            SHANNA.oracle
        ),
        Vec::<String>::new()
    );
}

const THRUN: Protected = Protected {
    name: "Thrun, Breaker of Silence",
    oracle: "This spell can't be countered.\nTrample\nThrun can't be the target of nongreen spells your opponents control or abilities from nongreen sources your opponents control.\nDuring your turn, Thrun has indestructible.",
    power: 5,
    toughness: 5,
};

/// CR 601.2c + CR 105.2: an opponent's nongreen spell or ability from a
/// nongreen source can't target Thrun; a green one can.
#[test]
fn thrun_cant_be_targeted_by_opponents_nongreen_sources() {
    assert!(!targetable(&THRUN, P0, Kind::Spell, Some(ManaColor::Black)));
    assert!(!targetable(&THRUN, P0, Kind::Ability, None));
    assert!(targetable(&THRUN, P0, Kind::Spell, Some(ManaColor::Green)));
    assert!(targetable(
        &THRUN,
        P0,
        Kind::Ability,
        Some(ManaColor::Green)
    ));
}

/// Control: his controller's own nongreen spell can target him.
#[test]
fn thrun_can_be_targeted_by_his_controllers_nongreen_spell() {
    assert!(targetable(&THRUN, P1, Kind::Spell, Some(ManaColor::Black)));
}

#[test]
fn thrun_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            THRUN.name,
            &["Trample"],
            &["Legendary", "Creature"],
            &["Troll", "Shaman"],
            THRUN.oracle
        ),
        Vec::<String>::new()
    );
}
const GAEAS_REVENGE: Protected = Protected {
    name: "Gaea's Revenge",
    oracle: "This spell can't be countered.\nHaste\nThis creature can't be the target of nongreen spells or abilities from nongreen sources.",
    power: 8,
    toughness: 5,
};

/// CR 601.2c + CR 105.2: no nongreen spell or ability from a nongreen source
/// can target Gaea's Revenge — its controller's included.
#[test]
fn gaeas_revenge_cant_be_targeted_by_any_nongreen_source() {
    assert!(!targetable(
        &GAEAS_REVENGE,
        P0,
        Kind::Spell,
        Some(ManaColor::Red)
    ));
    assert!(!targetable(
        &GAEAS_REVENGE,
        P1,
        Kind::Spell,
        Some(ManaColor::Red)
    ));
    assert!(!targetable(&GAEAS_REVENGE, P0, Kind::Ability, None));
}

/// Control: green spells and abilities from green sources can target it.
#[test]
fn gaeas_revenge_can_be_targeted_by_green_sources() {
    assert!(targetable(
        &GAEAS_REVENGE,
        P0,
        Kind::Spell,
        Some(ManaColor::Green)
    ));
    assert!(targetable(
        &GAEAS_REVENGE,
        P0,
        Kind::Ability,
        Some(ManaColor::Green)
    ));
}

#[test]
fn gaeas_revenge_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            GAEAS_REVENGE.name,
            &["Haste"],
            &["Creature"],
            &["Elemental"],
            GAEAS_REVENGE.oracle
        ),
        Vec::<String>::new()
    );
}

const FIENDSLAYER_PALADIN: Protected = Protected {
    name: "Fiendslayer Paladin",
    oracle: "First strike (This creature deals combat damage before creatures without first strike.)\nLifelink (Damage dealt by this creature also causes you to gain that much life.)\nThis creature can't be the target of black or red spells your opponents control.",
    power: 2,
    toughness: 2,
};

/// CR 601.2c + CR 105.2: an opponent's black or red spell can't target the
/// Paladin; an opponent's blue spell and black ability can.
#[test]
fn fiendslayer_paladin_turns_away_an_opponents_black_or_red_spell() {
    let paladin = &FIENDSLAYER_PALADIN;
    assert!(!targetable(
        paladin,
        P0,
        Kind::Spell,
        Some(ManaColor::Black)
    ));
    assert!(!targetable(paladin, P0, Kind::Spell, Some(ManaColor::Red)));
    assert!(targetable(paladin, P0, Kind::Spell, Some(ManaColor::Blue)));
    assert!(targetable(
        paladin,
        P0,
        Kind::Ability,
        Some(ManaColor::Black)
    ));
}

/// CR 601.2c: the restriction names the opponents' spells; its controller's own
/// black spell can target it.
#[test]
fn fiendslayer_paladin_can_be_targeted_by_its_controllers_black_spell() {
    assert!(targetable(
        &FIENDSLAYER_PALADIN,
        P1,
        Kind::Spell,
        Some(ManaColor::Black)
    ));
}

#[test]
fn fiendslayer_paladin_face_has_no_gap() {
    let gaps = gaps_with_subtypes(
        FIENDSLAYER_PALADIN.name,
        &["First strike", "Lifelink"],
        &["Creature"],
        &["Human", "Knight"],
        FIENDSLAYER_PALADIN.oracle,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const DISPLAY_OF_DOMINANCE: &str = "Choose one —\n• Destroy target blue or black noncreature permanent.\n• Permanents you control can't be the targets of blue or black spells your opponents control this turn.";

/// P0 resolves Display of Dominance's second mode with a creature on the
/// battlefield, then `caster` casts "Destroy target creature." of `color`: can it
/// target P0's creature? Two creatures of P1 keep the target prompt open.
fn targetable_after_display(caster: PlayerId, color: ManaColor) -> bool {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let guarded = sc.add_creature(P0, "Guarded Bear", 2, 2).id();
    sc.add_creature(P1, "Other Bear A", 2, 2);
    sc.add_creature(P1, "Other Bear B", 2, 2);
    let display = sc
        .add_spell_to_hand_from_oracle(P0, "Display of Dominance", true, DISPLAY_OF_DOMINANCE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let doom = sc
        .add_spell_to_hand_from_oracle(caster, "Doom", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .with_color(vec![color])
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&display].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: display,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Display of Dominance is cast");
    for _ in 0..10 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ModeChoice { .. } => GameAction::SelectModes { indices: vec![1] },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            _ => break,
        };
        runner.act(action).expect("Display of Dominance resolves");
    }
    assert!(
        runner.state().stack.is_empty(),
        "Display of Dominance resolved"
    );
    runner.state_mut().priority_player = caster;
    runner.state_mut().active_player = caster;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: caster };
    let card_id = runner.state().objects[&doom].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: doom,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
    let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone()
    else {
        panic!(
            "a target is asked for, got {:?}",
            runner.state().waiting_for
        );
    };
    let legal = &target_slots[0].legal_targets;
    assert!(legal.len() >= 2, "the other creatures stay targetable");
    legal.contains(&TargetRef::Object(guarded))
}

/// CR 601.2c + CR 105.2 + CR 611.2c: for the turn, an opponent's blue or black
/// spell can't target P0's permanents; an opponent's green spell can.
#[test]
fn display_of_dominance_turns_away_blue_or_black_spells_of_opponents() {
    assert!(!targetable_after_display(P1, ManaColor::Blue));
    assert!(!targetable_after_display(P1, ManaColor::Black));
    assert!(targetable_after_display(P1, ManaColor::Green));
}

/// CR 601.2c: the restriction names the opponents' spells; P0's own blue spell
/// can still target P0's creature.
#[test]
fn display_of_dominance_leaves_its_controllers_spells_alone() {
    assert!(targetable_after_display(P0, ManaColor::Blue));
}

#[test]
fn display_of_dominance_face_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Display of Dominance",
        &[],
        &["Instant"],
        &[],
        DISPLAY_OF_DOMINANCE,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// --- CR 615.7: a limited shield split among simultaneous sources ---
//
// "If damage would be dealt to the shielded permanent or player by two or more applicable
// sources at the same time, the player or the controller of the permanent chooses which damage
// the shield prevents." Each card below has two or more sources deal damage to one recipient at
// once. A shield of "the next N damage" on that recipient is split as its controller chooses
// (`WaitingFor::ShieldPreventionSplit`), and the share decides which source's damage goes
// through: the lifelink source makes it visible.

/// A shield of `n` on `recipient`, cast by P0 before the card.
fn shield_spell(sc: &mut GameScenario, n: u32) -> ObjectId {
    sc.add_spell_to_hand_from_oracle(
        P0,
        "Mending Hands",
        true,
        &format!("Prevent the next {n} damage that would be dealt to any target this turn."),
    )
    .with_mana_cost(ManaCost::generic(0))
    .id()
}

/// A shield prompt as asked: (chooser, damage source, remaining, min, max).
type SplitPrompt = (PlayerId, ObjectId, u32, u32, u32);

/// Drive the game until it rests, answering targets in order, modes with `modes`, and each
/// shield prompt with the next share (or its maximum once the shares run out).
fn drive(
    runner: &mut GameRunner,
    targets: &mut VecDeque<TargetRef>,
    modes: &[usize],
    shares: &mut VecDeque<u32>,
    prompts: &mut Vec<SplitPrompt>,
) {
    for _ in 0..200 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::ModeChoice { .. } => GameAction::SelectModes {
                indices: modes.to_vec(),
            },
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: targets.pop_front(),
                }
            }
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            WaitingFor::ShieldPreventionSplit {
                player,
                damage_source,
                remaining,
                min,
                max,
                ..
            } => {
                prompts.push((player, damage_source, remaining, min, max));
                GameAction::SubmitPayAmount {
                    amount: shares.pop_front().unwrap_or(max),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.pass_holding_team().expect("the holding team passes");
                continue;
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("the game advances");
    }
    panic!("the game did not rest");
}

/// Cast `spell` (P0's), then drive it to rest.
fn cast_and_drive(
    runner: &mut GameRunner,
    spell: ObjectId,
    targets: Vec<TargetRef>,
    modes: &[usize],
    shares: Vec<u32>,
    prompts: &mut Vec<SplitPrompt>,
) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the spell is cast");
    drive(
        runner,
        &mut targets.into(),
        modes,
        &mut shares.into(),
        prompts,
    );
}

/// What a shield play came to.
struct SplitOutcome {
    prompts: Vec<SplitPrompt>,
    /// Damage marked on the recipient creature (or life lost by the recipient player).
    dealt: u32,
    /// P0's life change (the lifelink source's damage).
    p0_gain: i32,
}

/// A battlefield for a spell whose sources are P0's creatures and whose recipient is P1's
/// creature: the spell, its targets (in announcement order), the lifelink source, the recipient.
struct SpellTable {
    spell: ObjectId,
    targets: Vec<TargetRef>,
    lifelinker: ObjectId,
    recipient: ObjectId,
    modes: Vec<usize>,
    /// An Aura and its host, attached once the game is built.
    attach: Option<(ObjectId, ObjectId)>,
}

/// Play the spell `table` sets up, with a shield of `shield` on the recipient first (none when
/// `None`), splitting it with `shares`.
fn play_spell_split(
    setup: impl Fn(&mut GameScenario) -> SpellTable,
    shield: Option<u32>,
    shares: Vec<u32>,
) -> (SplitOutcome, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let table = setup(&mut sc);
    let shield_spell = shield.map(|n| shield_spell(&mut sc, n));
    let mut runner = sc.build();
    if let Some((aura, host)) = table.attach {
        engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
    }
    let mut prompts = Vec::new();
    if let Some(spell) = shield_spell {
        cast_and_drive(
            &mut runner,
            spell,
            vec![TargetRef::Object(table.recipient)],
            &[],
            Vec::new(),
            &mut prompts,
        );
    }
    let life_before = runner.state().players[0].life;
    cast_and_drive(
        &mut runner,
        table.spell,
        table.targets.clone(),
        &table.modes,
        shares,
        &mut prompts,
    );
    let state = runner.state();
    assert!(state.stack.is_empty(), "the spell resolved");
    let dealt = state.objects[&table.recipient].damage_marked;
    (
        SplitOutcome {
            prompts,
            dealt,
            p0_gain: state.players[0].life - life_before,
        },
        table.lifelinker,
    )
}

/// P0's lifelink source (power `power`) and plain source (power `other`), P1's 0/20 recipient.
fn two_sources(sc: &mut GameScenario, power: i32, other: i32) -> (ObjectId, ObjectId, ObjectId) {
    typed_sources(sc, power, other, &[])
}

/// `two_sources` with both sources of the creature types `subtypes`.
fn typed_sources(
    sc: &mut GameScenario,
    power: i32,
    other: i32,
    subtypes: &[&str],
) -> (ObjectId, ObjectId, ObjectId) {
    let lifelinker = {
        let mut b = sc.add_creature(P0, "Lifelink Striker", power, power);
        b.lifelink();
        if !subtypes.is_empty() {
            b.with_subtypes(subtypes.to_vec());
        }
        b.id()
    };
    let plain = {
        let mut b = sc.add_creature(P0, "Plain Striker", other, other);
        if !subtypes.is_empty() {
            b.with_subtypes(subtypes.to_vec());
        }
        b.id()
    };
    let recipient = sc.add_creature(P1, "Shielded Wall", 0, 20).id();
    (lifelinker, plain, recipient)
}

fn spell_card(sc: &mut GameScenario, name: &str, instant: bool, oracle: &str) -> ObjectId {
    sc.add_spell_to_hand_from_oracle(P0, name, instant, oracle)
        .with_mana_cost(ManaCost::generic(0))
        .id()
}

/// The common checks: with a shield of 4 on the recipient, the lifelink source (power `ll`)
/// and the plain one (power `pl`) both meet it, P1 chooses the lifelink source's share inside
/// `[min, max]`, and each share decides the lifelink gain; with no shield the spell deals it all
/// and asks nothing.
#[track_caller]
fn assert_shield_split(setup: impl Fn(&mut GameScenario) -> SpellTable, ll: u32, pl: u32) {
    let shield = 4;
    let total = ll + pl;
    let max = shield.min(ll);
    let min = shield.saturating_sub(pl).min(max);
    assert!(min < max, "the case offers a choice");
    for share in [min, max] {
        let (outcome, lifelinker) = play_spell_split(&setup, Some(shield), vec![share]);
        assert_eq!(
            outcome.prompts.len(),
            1,
            "one split is asked: {:?}",
            outcome.prompts
        );
        let (player, source, remaining, lo, hi) = outcome.prompts[0];
        assert_eq!(player, P1, "the recipient's controller chooses");
        assert_eq!(remaining, shield);
        if source == lifelinker {
            assert_eq!((lo, hi), (min, max));
            assert_eq!(outcome.p0_gain, (ll - share) as i32, "share {share}");
        } else {
            // The plain source was asked first: its share leaves the rest for the lifelinker.
            let plain_share = share.min(pl);
            let left = shield - plain_share;
            assert_eq!(outcome.p0_gain, ll.saturating_sub(left) as i32);
        }
        assert_eq!(outcome.dealt, total - shield, "share {share}");
    }
    // Control: no shield, no prompt, all the damage.
    let (outcome, _) = play_spell_split(&setup, None, Vec::new());
    assert!(outcome.prompts.is_empty());
    assert_eq!(outcome.dealt, total);
    assert_eq!(outcome.p0_gain, ll as i32);
}

const ALLIES_AT_LAST: &str = "Affinity for Allies (This spell costs {1} less to cast for each Ally you control.)\nUp to two target creatures you control each deal damage equal to their power to target creature an opponent controls.";

#[test]
fn allies_at_last_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, pl, wall) = two_sources(sc, 3, 4);
            SpellTable {
                spell: spell_card(sc, "Allies at Last", true, ALLIES_AT_LAST),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        3,
        4,
    );
}

const COMMON_GOAL: &str = "One or two target creatures you control each deal damage equal to their power to target creature an opponent controls.";

#[test]
fn common_goal_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, pl, wall) = two_sources(sc, 3, 4);
            SpellTable {
                spell: spell_card(sc, "Common Goal", false, COMMON_GOAL),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        3,
        4,
    );
}

const BAND_TOGETHER: &str = "Up to two target creatures you control each deal damage equal to their power to another target creature.";

#[test]
fn band_together_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, pl, wall) = two_sources(sc, 3, 4);
            SpellTable {
                spell: spell_card(sc, "Band Together", true, BAND_TOGETHER),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        3,
        4,
    );
}

const COORDINATED_CLOBBERING: &str = "Tap one or two target untapped creatures you control. They each deal damage equal to their power to target creature an opponent controls.";

#[test]
fn coordinated_clobbering_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, pl, wall) = two_sources(sc, 3, 4);
            SpellTable {
                spell: spell_card(sc, "Coordinated Clobbering", false, COORDINATED_CLOBBERING),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        3,
        4,
    );
}

const TERRIFIC_TEAM_UP: &str = "This spell costs {2} less to cast if you control a permanent with mana value 4 or greater.\nOne or two target creatures you control each get +1/+0 until end of turn. They each deal damage equal to their power to target creature an opponent controls.";

/// The +1/+0 comes first: 3 and 4 power deal 4 and 5.
#[test]
fn terrific_team_up_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, pl, wall) = two_sources(sc, 3, 4);
            SpellTable {
                spell: spell_card(sc, "Terrific Team-Up", true, TERRIFIC_TEAM_UP),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        4,
        5,
    );
}

const FRIENDLY_RIVALRY: &str = "Target creature you control and up to one other target legendary creature you control each deal damage equal to their power to target creature you don't control.";

#[test]
fn friendly_rivalry_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let ll = {
                let mut b = sc.add_creature(P0, "Lifelink Striker", 3, 3);
                b.lifelink();
                b.id()
            };
            let pl = {
                let mut b = sc.add_creature(P0, "Legendary Striker", 4, 4);
                b.as_legendary();
                b.id()
            };
            let wall = sc.add_creature(P1, "Shielded Wall", 0, 20).id();
            SpellTable {
                spell: spell_card(sc, "Friendly Rivalry", true, FRIENDLY_RIVALRY),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        3,
        4,
    );
}

const MOONLIGHT_HUNT: &str = "Choose target creature you don't control. Each creature you control that's a Wolf or a Werewolf deals damage equal to its power to that creature.";

#[test]
fn moonlight_hunt_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let ll = {
                let mut b = sc.add_creature(P0, "Lifelink Wolf", 3, 3);
                b.lifelink();
                b.with_subtypes(vec!["Wolf"]);
                b.id()
            };
            {
                let mut b = sc.add_creature(P0, "Werewolf", 4, 4);
                b.with_subtypes(vec!["Human", "Werewolf"]);
            }
            // Not a Wolf or a Werewolf: it deals no damage.
            sc.add_creature(P0, "Bystander", 5, 5);
            let wall = sc.add_creature(P1, "Shielded Wall", 0, 20).id();
            SpellTable {
                spell: spell_card(sc, "Moonlight Hunt", true, MOONLIGHT_HUNT),
                targets: vec![TargetRef::Object(wall)],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        3,
        4,
    );
}

const KAMAHLS_WILL: &str = "Choose one. If you control a commander as you cast this spell, you may choose both instead.\n• Until end of turn, any number of target lands you control become 1/1 Elemental creatures with vigilance, indestructible, and haste. They're still lands.\n• Choose target creature you don't control. Each creature you control deals damage equal to its power to that creature.";

#[test]
fn kamahls_will_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, _, wall) = two_sources(sc, 3, 4);
            SpellTable {
                spell: spell_card(sc, "Kamahl's Will", true, KAMAHLS_WILL),
                targets: vec![TargetRef::Object(wall)],
                lifelinker: ll,
                recipient: wall,
                modes: vec![1],
                attach: None,
            }
        },
        3,
        4,
    );
}

const SIGNATURE_SLAM: &str = "Put a +1/+1 counter on target creature you control, then each modified creature you control deals damage equal to its power to target creature you don't control. (Equipment, Auras you control, and counters are modifications.)";

/// The lifelink source gets the counter (3 → 4); the other already has one (3 + 1 = 4); the
/// unmodified bystander deals none.
#[test]
fn signature_slam_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let ll = {
                let mut b = sc.add_creature(P0, "Lifelink Striker", 3, 3);
                b.lifelink();
                b.id()
            };
            {
                let mut b = sc.add_creature(P0, "Modified Striker", 3, 3);
                b.with_plus_counters(1);
            }
            sc.add_creature(P0, "Bystander", 5, 5);
            let wall = sc.add_creature(P1, "Shielded Wall", 0, 20).id();
            SpellTable {
                spell: spell_card(sc, "Signature Slam", true, SIGNATURE_SLAM),
                targets: vec![TargetRef::Object(ll), TargetRef::Object(wall)],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        4,
        4,
    );
}

const NISSAS_JUDGMENT: &str = "Support 2. (Put a +1/+1 counter on each of up to two target creatures.)\nChoose up to one target creature an opponent controls. Each creature you control with a +1/+1 counter on it deals damage equal to its power to that creature.";

/// Support puts a counter on each source (3 → 4, 3 → 4); the bystander without one deals none.
#[test]
fn nissas_judgment_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, pl, wall) = two_sources(sc, 3, 3);
            sc.add_creature(P0, "Bystander", 5, 5);
            SpellTable {
                spell: spell_card(sc, "Nissa's Judgment", false, NISSAS_JUDGMENT),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        4,
        4,
    );
}

const RAKDOS_CHARM: &str = "Choose one —\n• Exile target player's graveyard.\n• Destroy target artifact.\n• Each creature deals 1 damage to its controller.";

/// Rakdos Charm's third mode, with P1's two creatures (one with lifelink) dealing 1 damage each
/// to P1 and P1 shielded for 1. (P1's life after the charm, prompts.)
fn rakdos_charm_on_shielded_player(
    shield: Option<u32>,
    shares: Vec<u32>,
) -> (i32, Vec<SplitPrompt>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let lifelinker = {
        let mut b = sc.add_creature(P1, "Lifelink Bat", 1, 1);
        b.lifelink();
        b.id()
    };
    sc.add_creature(P1, "Plain Bat", 1, 1);
    let charm = spell_card(&mut sc, "Rakdos Charm", true, RAKDOS_CHARM);
    let shield_spell = shield.map(|n| shield_spell(&mut sc, n));
    let mut runner = sc.build();
    let mut prompts = Vec::new();
    if let Some(spell) = shield_spell {
        cast_and_drive(
            &mut runner,
            spell,
            vec![TargetRef::Player(P1)],
            &[],
            Vec::new(),
            &mut prompts,
        );
    }
    cast_and_drive(&mut runner, charm, Vec::new(), &[2], shares, &mut prompts);
    assert!(runner.state().stack.is_empty());
    for (_, source, ..) in &prompts {
        assert_eq!(*source, lifelinker, "the first creature's share is asked");
    }
    (runner.state().players[1].life, prompts)
}

/// CR 615.7: P1 chooses which creature's 1 damage the shield of 1 prevents. Given to the
/// lifelink Bat, the plain Bat's 1 goes through (19). Given to the plain Bat, the lifelink Bat
/// deals 1 and P1 gains 1 (20).
#[test]
fn rakdos_charm_lets_the_damaged_player_split_the_shield() {
    let (life, prompts) = rakdos_charm_on_shielded_player(Some(1), vec![1]);
    assert_eq!(prompts, vec![(P1, prompts[0].1, 1, 0, 1)]);
    assert_eq!(life, 19);
    let (life, prompts) = rakdos_charm_on_shielded_player(Some(1), vec![0]);
    assert_eq!(prompts.len(), 1);
    assert_eq!(life, 20);
    // Control: unshielded, both Bats deal 1 and the lifelink Bat gains 1.
    let (life, prompts) = rakdos_charm_on_shielded_player(None, Vec::new());
    assert!(prompts.is_empty());
    assert_eq!(life, 19);
}

const GRIM_CONTEST: &str = "Choose target creature you control and target creature an opponent controls. Each of those creatures deals damage equal to its toughness to the other.";

/// Each recipient meets one source, so a shield is spent on it with no split to ask: P0's 2/5
/// deals 5 to P1's 1/9, of which the shield of 3 prevents 3, and the 1/9 deals 9 back.
#[test]
fn grim_contest_spends_a_shield_on_its_one_source() {
    for (shield, expected) in [(Some(3), 2), (None, 5)] {
        let mut sc = GameScenario::new();
        sc.at_phase(Phase::PreCombatMain);
        let mine = sc.add_creature(P0, "Tough Striker", 2, 5).id();
        let theirs = sc.add_creature(P1, "Tall Target", 1, 9).id();
        let contest = spell_card(&mut sc, "Grim Contest", true, GRIM_CONTEST);
        let shield_spell = shield.map(|n| shield_spell(&mut sc, n));
        let mut runner = sc.build();
        let mut prompts = Vec::new();
        if let Some(spell) = shield_spell {
            cast_and_drive(
                &mut runner,
                spell,
                vec![TargetRef::Object(theirs)],
                &[],
                Vec::new(),
                &mut prompts,
            );
        }
        cast_and_drive(
            &mut runner,
            contest,
            vec![TargetRef::Object(mine), TargetRef::Object(theirs)],
            &[],
            Vec::new(),
            &mut prompts,
        );
        assert!(prompts.is_empty());
        assert_eq!(runner.state().objects[&theirs].damage_marked, expected);
        // The 1/9 deals 9 to the 2/5, which dies (CR 704.5g).
        assert_eq!(
            runner.state().objects[&mine].zone,
            engine::types::zones::Zone::Graveyard
        );
    }
}

const GRACEFUL_TAKEDOWN: &str = "Any number of target enchanted creatures you control and up to one other target creature you control each deal damage equal to their power to target creature you don't control.";

/// The enchanted lifelink source is the "any number" target, the plain one the "up to one
/// other" target.
#[test]
fn graceful_takedown_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, pl, wall) = two_sources(sc, 3, 4);
            let aura = {
                let mut b = sc.add_enchantment_from_oracle(P0, "Plain Aura", "Enchant creature");
                b.with_subtypes(vec!["Aura"]);
                b.id()
            };
            SpellTable {
                spell: spell_card(sc, "Graceful Takedown", false, GRACEFUL_TAKEDOWN),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: Some((aura, ll)),
            }
        },
        3,
        4,
    );
}

const BARTZ_AND_BOKO: &str = "Affinity for Birds (This spell costs {1} less to cast for each Bird you control.)\nWhen Bartz and Boko enters, each other Bird you control deals damage equal to its power to target creature an opponent controls.";

/// The entry trigger: the two other Birds deal their power to P1's creature.
#[test]
fn bartz_and_boko_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, _, wall) = typed_sources(sc, 3, 4, &["Bird"]);
            let bartz = {
                let mut b =
                    sc.add_creature_to_hand_from_oracle(P0, "Bartz and Boko", 4, 3, BARTZ_AND_BOKO);
                b.with_mana_cost(ManaCost::generic(0));
                b.with_subtypes(vec!["Human", "Bird"]);
                b.as_legendary();
                b.id()
            };
            SpellTable {
                spell: bartz,
                targets: vec![TargetRef::Object(wall)],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        3,
        4,
    );
}

/// Activate `ability_index` of P0's `source`, then drive it to rest.
fn activate_and_drive(
    runner: &mut GameRunner,
    source: ObjectId,
    ability_index: usize,
    targets: Vec<TargetRef>,
    shares: Vec<u32>,
    prompts: &mut Vec<SplitPrompt>,
) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability is activated");
    drive(
        runner,
        &mut targets.into(),
        &[],
        &mut shares.into(),
        prompts,
    );
}

const SARKHAN_THE_MAD: &str = "0: Reveal the top card of your library and put it into your hand. Sarkhan deals damage to himself equal to that card's mana value.\n−2: Target creature's controller sacrifices it, then that player creates a 5/5 red Dragon creature token with flying.\n−4: Each Dragon creature you control deals damage equal to its power to target player or planeswalker.";

/// Sarkhan the Mad's −4 with P0's 3-power lifelink Dragon and 4-power Dragon aimed at P1,
/// shielded for `shield`. (P1's life lost, P0's life gained, prompts.)
fn sarkhan_the_mad_minus_four(
    shield: Option<u32>,
    shares: Vec<u32>,
) -> (i32, i32, Vec<SplitPrompt>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let sarkhan = sc
        .add_planeswalker_from_oracle(P0, "Sarkhan the Mad", "Sarkhan", 7, SARKHAN_THE_MAD)
        .id();
    typed_sources(&mut sc, 3, 4, &["Dragon"]);
    let shield_spell = shield.map(|n| shield_spell(&mut sc, n));
    let mut runner = sc.build();
    let mut prompts = Vec::new();
    if let Some(spell) = shield_spell {
        cast_and_drive(
            &mut runner,
            spell,
            vec![TargetRef::Player(P1)],
            &[],
            Vec::new(),
            &mut prompts,
        );
    }
    let (p0, p1) = (
        runner.state().players[0].life,
        runner.state().players[1].life,
    );
    activate_and_drive(
        &mut runner,
        sarkhan,
        2,
        vec![TargetRef::Player(P1)],
        shares,
        &mut prompts,
    );
    let state = runner.state();
    assert!(state.stack.is_empty());
    (
        p1 - state.players[1].life,
        state.players[0].life - p0,
        prompts,
    )
}

/// CR 615.7: the shield of 4 on P1 meets 3 + 4 damage. P1 gives the lifelink Dragon 3 of it
/// (P0 gains nothing) or none (P0 gains 3); P1 loses 3 either way.
#[test]
fn sarkhan_the_mad_lets_the_damaged_player_split_the_shield() {
    let (lost, gained, prompts) = sarkhan_the_mad_minus_four(Some(4), vec![3]);
    assert_eq!(prompts.len(), 1, "{prompts:?}");
    let (player, _, remaining, min, max) = prompts[0];
    assert_eq!((player, remaining, min, max), (P1, 4, 0, 3));
    assert_eq!((lost, gained), (3, 0));
    let (lost, gained, _) = sarkhan_the_mad_minus_four(Some(4), vec![0]);
    assert_eq!((lost, gained), (3, 3));
    let (lost, gained, prompts) = sarkhan_the_mad_minus_four(None, Vec::new());
    assert!(prompts.is_empty());
    assert_eq!((lost, gained), (7, 3));
}

const MASTER_OF_THE_WILD_HUNT: &str = "At the beginning of your upkeep, create a 2/2 green Wolf creature token.\n{T}: Tap all untapped Wolf creatures you control. Each Wolf tapped this way deals damage equal to its power to target creature. That creature deals damage equal to its power divided as its controller chooses among any number of those Wolves.";

/// The Master's ability with P0's 3-power lifelink Wolf and 4-power Wolf aimed at P1's 0/20,
/// shielded for `shield`. (Damage on the 0/20, P0's life gained, prompts.)
fn master_of_the_wild_hunt(shield: Option<u32>, shares: Vec<u32>) -> (u32, i32, Vec<SplitPrompt>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let master = sc
        .add_creature_from_oracle(P0, "Master of the Wild Hunt", 3, 3, MASTER_OF_THE_WILD_HUNT)
        .id();
    let (_, _, wall) = typed_sources(&mut sc, 3, 4, &["Wolf"]);
    let shield_spell = shield.map(|n| shield_spell(&mut sc, n));
    let mut runner = sc.build();
    let mut prompts = Vec::new();
    if let Some(spell) = shield_spell {
        cast_and_drive(
            &mut runner,
            spell,
            vec![TargetRef::Object(wall)],
            &[],
            Vec::new(),
            &mut prompts,
        );
    }
    let p0 = runner.state().players[0].life;
    activate_and_drive(
        &mut runner,
        master,
        0,
        vec![TargetRef::Object(wall)],
        shares,
        &mut prompts,
    );
    let state = runner.state();
    assert!(state.stack.is_empty());
    (
        state.objects[&wall].damage_marked,
        state.players[0].life - p0,
        prompts,
    )
}

/// CR 615.7: the Wolves' 3 + 4 meet the shield of 4 on the 0/20 (whose 0 power deals nothing
/// back); P1 splits it.
#[test]
fn master_of_the_wild_hunt_lets_the_shield_be_split() {
    let (dealt, gained, prompts) = master_of_the_wild_hunt(Some(4), vec![3]);
    assert_eq!(prompts.len(), 1, "{prompts:?}");
    let (player, _, remaining, min, max) = prompts[0];
    assert_eq!((player, remaining, min, max), (P1, 4, 0, 3));
    assert_eq!((dealt, gained), (3, 0));
    let (dealt, gained, _) = master_of_the_wild_hunt(Some(4), vec![0]);
    assert_eq!((dealt, gained), (3, 3));
    let (dealt, gained, prompts) = master_of_the_wild_hunt(None, Vec::new());
    assert!(prompts.is_empty());
    assert_eq!((dealt, gained), (7, 3));
}

/// The ability's second half: P1's 2/20 deals its 2 back, divided as P1 chooses among the
/// tapped Wolves, a choice made as the ability resolves (CR 608.2d). P1 puts all 2 on the 3/3
/// lifelink Wolf.
#[test]
fn master_of_the_wild_hunt_target_divides_its_damage_among_the_wolves() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let master = sc
        .add_creature_from_oracle(P0, "Master of the Wild Hunt", 3, 3, MASTER_OF_THE_WILD_HUNT)
        .id();
    let (ll, pl, _) = typed_sources(&mut sc, 3, 4, &["Wolf"]);
    let biter = sc.add_creature(P1, "Biting Wall", 2, 20).id();
    // Not a Wolf: neither tapped nor dealt damage.
    let bystander = sc.add_creature(P0, "Bystander", 5, 5).id();
    let mut runner = sc.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: master,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability is activated");
    let mut targets = VecDeque::from([TargetRef::Object(biter)]);
    let mut divided = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DistributeAmong {
                player,
                total,
                targets: among,
                ..
            } => {
                assert_eq!(player, P1, "the damaged creature's controller divides");
                assert_eq!(total, 2);
                assert!(among.contains(&TargetRef::Object(ll)));
                assert!(among.contains(&TargetRef::Object(pl)));
                assert!(!among.contains(&TargetRef::Object(bystander)));
                runner
                    .act(GameAction::DistributeAmong {
                        distribution: vec![(TargetRef::Object(ll), 2)],
                    })
                    .expect("the division is legal");
                divided = true;
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: targets.pop_front(),
                    })
                    .expect("the target is legal");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.pass_holding_team().expect("priority passes");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(divided, "the division was asked");
    let state = runner.state();
    assert_eq!(state.objects[&biter].damage_marked, 7);
    assert_eq!(state.objects[&ll].damage_marked, 2);
    assert_eq!(state.objects[&pl].damage_marked, 0);
    assert!(state.objects[&ll].tapped && state.objects[&pl].tapped);
    assert!(!state.objects[&bystander].tapped);
}

const SARKHAN_THE_MASTERLESS: &str = "Whenever a creature attacks you or a planeswalker you control, each Dragon you control deals 1 damage to that creature.\n+1: Until end of turn, each planeswalker you control becomes a 4/4 red Dragon creature and gains flying.\n−3: Create a 4/4 red Dragon creature token with flying.";

/// P1's 0/20 attacks P0, whose Sarkhan the Masterless has each of P0's two Dragons (one with
/// lifelink) deal 1 damage to it, shielded for `shield`. (Damage on the attacker, P0's life
/// gained, prompts.)
fn sarkhan_the_masterless_attack(
    shield: Option<u32>,
    shares: Vec<u32>,
) -> (u32, i32, Vec<SplitPrompt>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_planeswalker_from_oracle(
        P0,
        "Sarkhan the Masterless",
        "Sarkhan",
        5,
        SARKHAN_THE_MASTERLESS,
    );
    let (_, _, attacker) = typed_sources(&mut sc, 3, 4, &["Dragon"]);
    let shield_spell = shield.map(|n| shield_spell(&mut sc, n));
    let mut runner = sc.build();
    let mut prompts = Vec::new();
    if let Some(spell) = shield_spell {
        cast_and_drive(
            &mut runner,
            spell,
            vec![TargetRef::Object(attacker)],
            &[],
            Vec::new(),
            &mut prompts,
        );
    }
    let p0 = runner.state().players[0].life;
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, engine::game::combat::AttackTarget::Player(P0))])
        .expect("P1 attacks");
    drive(
        &mut runner,
        &mut VecDeque::new(),
        &[],
        &mut shares.into(),
        &mut prompts,
    );
    let state = runner.state();
    assert!(state.stack.is_empty());
    (
        state.objects[&attacker].damage_marked,
        state.players[0].life - p0,
        prompts,
    )
}

/// CR 615.7: the Dragons' 1 + 1 meet the shield of 1 on the attacker; P1 gives it to the
/// lifelink Dragon's damage (P0 gains nothing) or to the other's (P0 gains 1).
#[test]
fn sarkhan_the_masterless_lets_the_attacker_split_the_shield() {
    let (dealt, gained, prompts) = sarkhan_the_masterless_attack(Some(1), vec![1]);
    assert_eq!(prompts.len(), 1, "{prompts:?}");
    let (player, _, remaining, min, max) = prompts[0];
    assert_eq!((player, remaining, min, max), (P1, 1, 0, 1));
    assert_eq!((dealt, gained), (1, 0));
    let (dealt, gained, _) = sarkhan_the_masterless_attack(Some(1), vec![0]);
    assert_eq!((dealt, gained), (1, 1));
    let (dealt, gained, prompts) = sarkhan_the_masterless_attack(None, Vec::new());
    assert!(prompts.is_empty());
    assert_eq!((dealt, gained), (2, 1));
}

const THE_BEARS_OF_LITTJARA: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Create a 2/2 blue Shapeshifter creature token with changeling.\nII — Any number of target Shapeshifter creatures you control have base power and toughness 4/4.\nIII — Choose up to one target creature or planeswalker. Each creature with power 4 or greater you control deals damage equal to its power to that permanent.";

/// Chapter III of The Bears of Littjara (two lore counters, a third added after P0's draw step)
/// with P0's 4-power lifelink creature and 5-power creature (and a 3-power one, which deals
/// none) aimed at P1's 0/20, shielded for `shield` in P0's upkeep. (Damage on the 0/20, P0's
/// life gained, prompts.)
fn bears_of_littjara_chapter_three(
    shield: Option<u32>,
    shares: Vec<u32>,
) -> (u32, i32, Vec<SplitPrompt>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Upkeep);
    sc.with_library_top(P0, &["Plains", "Plains"]);
    let saga = sc
        .add_creature(P0, "The Bears of Littjara", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .with_mana_cost(ManaCost::generic(2))
        .from_oracle_text(THE_BEARS_OF_LITTJARA)
        .id();
    // CR 714.3a: the Saga has the lore counters it has.
    sc.with_counter(saga, engine::types::counter::CounterType::Lore, 2);
    let (_, _, wall) = typed_sources(&mut sc, 4, 5, &[]);
    sc.add_creature(P0, "Small Bystander", 3, 3);
    let shield_spell = shield.map(|n| shield_spell(&mut sc, n));
    let mut runner = sc.build();
    let mut prompts = Vec::new();
    if let Some(spell) = shield_spell {
        cast_and_drive(
            &mut runner,
            spell,
            vec![TargetRef::Object(wall)],
            &[],
            Vec::new(),
            &mut prompts,
        );
    }
    let p0 = runner.state().players[0].life;
    // CR 714.3b: after the draw step, a lore counter is added and chapter III triggers.
    for _ in 0..20 {
        let state = runner.state();
        if state.phase == Phase::PreCombatMain
            || !matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        runner.pass_holding_team().expect("the turn advances");
    }
    drive(
        &mut runner,
        &mut VecDeque::from([TargetRef::Object(wall)]),
        &[],
        &mut shares.into(),
        &mut prompts,
    );
    let state = runner.state();
    assert_eq!(state.phase, Phase::PreCombatMain);
    assert!(state.stack.is_empty());
    (
        state.objects[&wall].damage_marked,
        state.players[0].life - p0,
        prompts,
    )
}

/// CR 615.7: the 4 + 5 meet the shield of 4 on the 0/20; P1 splits it.
#[test]
fn the_bears_of_littjara_let_the_shield_be_split() {
    let (dealt, gained, prompts) = bears_of_littjara_chapter_three(Some(4), vec![4]);
    assert_eq!(prompts.len(), 1, "{prompts:?}");
    let (player, _, remaining, min, max) = prompts[0];
    assert_eq!((player, remaining, min, max), (P1, 4, 0, 4));
    assert_eq!((dealt, gained), (5, 0));
    let (dealt, gained, _) = bears_of_littjara_chapter_three(Some(4), vec![0]);
    assert_eq!((dealt, gained), (5, 4));
    let (dealt, gained, prompts) = bears_of_littjara_chapter_three(None, Vec::new());
    assert!(prompts.is_empty());
    assert_eq!((dealt, gained), (9, 4));
}

/// The faces of the cards above carry no coverage gap: the shared-shield split they once lacked
/// is offered (CR 615.7).
#[test]
fn shared_shield_card_faces_have_no_gap() {
    type Face = (
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
        &'static [&'static str],
        &'static str,
    );
    let faces: &[Face] = &[
        ("Allies at Last", &["Affinity"], &["Instant"], &[], "Affinity for Allies (This spell costs {1} less to cast for each Ally you control.)\nUp to two target creatures you control each deal damage equal to their power to target creature an opponent controls."),
        ("Common Goal", &[], &["Sorcery"], &[], "One or two target creatures you control each deal damage equal to their power to target creature an opponent controls."),
        ("Band Together", &[], &["Instant"], &[], "Up to two target creatures you control each deal damage equal to their power to another target creature."),
        ("Coordinated Clobbering", &[], &["Sorcery"], &[], "Tap one or two target untapped creatures you control. They each deal damage equal to their power to target creature an opponent controls."),
        ("Terrific Team-Up", &[], &["Instant"], &[], "This spell costs {2} less to cast if you control a permanent with mana value 4 or greater.\nOne or two target creatures you control each get +1/+0 until end of turn. They each deal damage equal to their power to target creature an opponent controls."),
        ("Friendly Rivalry", &[], &["Instant"], &[], "Target creature you control and up to one other target legendary creature you control each deal damage equal to their power to target creature you don't control."),
        ("Moonlight Hunt", &[], &["Instant"], &[], "Choose target creature you don't control. Each creature you control that's a Wolf or a Werewolf deals damage equal to its power to that creature."),
        ("Kamahl's Will", &[], &["Instant"], &[], "Choose one. If you control a commander as you cast this spell, you may choose both instead.\n• Until end of turn, any number of target lands you control become 1/1 Elemental creatures with vigilance, indestructible, and haste. They're still lands.\n• Choose target creature you don't control. Each creature you control deals damage equal to its power to that creature."),
        ("Signature Slam", &[], &["Instant"], &[], "Put a +1/+1 counter on target creature you control, then each modified creature you control deals damage equal to its power to target creature you don't control. (Equipment, Auras you control, and counters are modifications.)"),
        ("Nissa's Judgment", &["Support"], &["Sorcery"], &[], "Support 2. (Put a +1/+1 counter on each of up to two target creatures.)\nChoose up to one target creature an opponent controls. Each creature you control with a +1/+1 counter on it deals damage equal to its power to that creature."),
        ("Rakdos Charm", &[], &["Instant"], &[], "Choose one —\n• Exile target player's graveyard.\n• Destroy target artifact.\n• Each creature deals 1 damage to its controller."),
        ("Grim Contest", &[], &["Instant"], &[], "Choose target creature you control and target creature an opponent controls. Each of those creatures deals damage equal to its toughness to the other."),
        ("Graceful Takedown", &[], &["Sorcery"], &[], "Any number of target enchanted creatures you control and up to one other target creature you control each deal damage equal to their power to target creature you don't control."),
        ("Bartz and Boko", &["Affinity"], &["Legendary", "Creature"], &["Human", "Bird"], "Affinity for Birds (This spell costs {1} less to cast for each Bird you control.)\nWhen Bartz and Boko enters, each other Bird you control deals damage equal to its power to target creature an opponent controls."),
        ("Sarkhan the Mad", &[], &["Legendary", "Planeswalker"], &["Sarkhan"], "0: Reveal the top card of your library and put it into your hand. Sarkhan deals damage to himself equal to that card's mana value.\n−2: Target creature's controller sacrifices it, then that player creates a 5/5 red Dragon creature token with flying.\n−4: Each Dragon creature you control deals damage equal to its power to target player or planeswalker."),
        ("Master of the Wild Hunt", &[], &["Creature"], &["Human", "Shaman"], "At the beginning of your upkeep, create a 2/2 green Wolf creature token.\n{T}: Tap all untapped Wolf creatures you control. Each Wolf tapped this way deals damage equal to its power to target creature. That creature deals damage equal to its power divided as its controller chooses among any number of those Wolves."),
        ("Sarkhan the Masterless", &[], &["Legendary", "Planeswalker"], &["Sarkhan"], "Whenever a creature attacks you or a planeswalker you control, each Dragon you control deals 1 damage to that creature.\n+1: Until end of turn, each planeswalker you control becomes a 4/4 red Dragon creature and gains flying.\n−3: Create a 4/4 red Dragon creature token with flying."),
        ("The Bears of Littjara", &[], &["Enchantment"], &["Saga"], "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Create a 2/2 blue Shapeshifter creature token with changeling.\nII — Any number of target Shapeshifter creatures you control have base power and toughness 4/4.\nIII — Choose up to one target creature or planeswalker. Each creature with power 4 or greater you control deals damage equal to its power to that permanent."),
        ("Tandem Takedown", &[], &["Instant"], &[], TANDEM_TAKEDOWN),
    ];
    for (name, keywords, types, subtypes, oracle) in faces {
        let gaps = gaps_with_subtypes(name, keywords, types, subtypes, oracle);
        assert!(gaps.is_empty(), "{name}: {gaps:?}");
    }
}

const AUTUMNS_VEIL: &str = "Spells you control can't be countered by blue or black spells this turn, and creatures you control can't be the targets of blue or black spells this turn.";

/// CR 601.2c: Autumn's Veil's second clause has its own subject. Its restriction is not read
/// onto the first clause's spells (which would drop "can't be countered" and leave the
/// creatures targetable): the face keeps an honest gap until a counter prohibition can name
/// the countering spell's colors.
#[test]
fn autumns_veil_keeps_an_honest_gap() {
    let gaps = gaps_with_subtypes("Autumn's Veil", &[], &["Instant"], &[], AUTUMNS_VEIL);
    assert!(!gaps.is_empty(), "Autumn's Veil must not read as supported");
}

const TANDEM_TAKEDOWN: &str = "Up to two target creatures you control each get +1/+0 until end of turn. They each deal damage equal to their power to another target creature, planeswalker, or battle.";

#[test]
fn tandem_takedown_lets_the_shield_be_split() {
    assert_shield_split(
        |sc| {
            let (ll, pl, wall) = two_sources(sc, 3, 4);
            SpellTable {
                spell: spell_card(sc, "Tandem Takedown", true, TANDEM_TAKEDOWN),
                targets: vec![
                    TargetRef::Object(ll),
                    TargetRef::Object(pl),
                    TargetRef::Object(wall),
                ],
                lifelinker: ll,
                recipient: wall,
                modes: Vec::new(),
                attach: None,
            }
        },
        4,
        5,
    );
}

/// A Tandem Takedown table: P0's two creatures (power 3 and 4), the spell, and the
/// recipient `recipient` builds on P1's side.
fn tandem_table(
    recipient: impl FnOnce(&mut GameScenario) -> ObjectId,
) -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let first = sc.add_creature(P0, "First Striker", 3, 3).id();
    let second = sc.add_creature(P0, "Second Striker", 4, 4).id();
    let target = recipient(&mut sc);
    let spell = spell_card(&mut sc, "Tandem Takedown", true, TANDEM_TAKEDOWN);
    (sc.build(), spell, first, second, target)
}

/// CR 601.2c + CR 115.1: one recipient slot after the up-to-two sources ("their power" is
/// no new instance of "target"); a planeswalker recipient takes 4 + 5 after the +1/+0.
#[test]
fn tandem_takedown_damages_a_planeswalker_with_both_pumped_creatures() {
    let (mut runner, spell, first, second, walker) = tandem_table(|sc| {
        sc.add_planeswalker_from_oracle(P1, "Distant Walker", "Ajani", 12, "")
            .id()
    });
    let mut prompts = Vec::new();
    cast_and_drive(
        &mut runner,
        spell,
        vec![
            TargetRef::Object(first),
            TargetRef::Object(second),
            TargetRef::Object(walker),
        ],
        &[],
        Vec::new(),
        &mut prompts,
    );
    assert!(prompts.is_empty());
    assert_eq!(runner.state().objects[&walker].loyalty, Some(3));
    assert_eq!(runner.state().objects[&first].power, Some(4));
    assert_eq!(runner.state().objects[&second].power, Some(5));
}

/// CR 115.1: "another target creature" can't be one of the up-to-two targets: naming a
/// pumped creature as the recipient is refused (the control names P1's creature instead).
#[test]
fn tandem_takedown_recipient_is_another_creature() {
    let (mut runner, spell, first, second, _) =
        tandem_table(|sc| sc.add_creature(P1, "Wall", 0, 20).id());
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the spell is cast");
    for pick in [first, second] {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(pick)),
            })
            .expect("a source is chosen");
    }
    let refused = runner.act(GameAction::ChooseTarget {
        target: Some(TargetRef::Object(first)),
    });
    assert!(refused.is_err(), "a source can't be the recipient");
}

const OSCORP_INDUSTRIES: &str = "This land enters tapped.\nWhen this land enters from a graveyard, you lose 2 life.\n{T}: Add {U}, {B}, or {R}.\nMayhem (You may play this card from your graveyard if you discarded it this turn. Timing rules still apply.)";

/// Oscorp Industries built as the card data builds it: no keyword list, so Mayhem must come
/// from the Oracle line itself. P0 holds it (in hand or graveyard) and a 0-cost "Discard a
/// card." spell.
fn oscorp_table(in_graveyard: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let oscorp = {
        let mut b = if in_graveyard {
            sc.add_land_to_graveyard(P0, "Oscorp Industries")
        } else {
            sc.add_land_to_hand(P0, "Oscorp Industries")
        };
        b.from_oracle_text_with_keywords(&[], OSCORP_INDUSTRIES);
        b.id()
    };
    let purge = spell_card(&mut sc, "Careful Purge", true, "Discard a card.");
    let library: Vec<String> = (1..=8).map(|i| format!("Filler {i}")).collect();
    let library: Vec<&str> = library.iter().map(String::as_str).collect();
    sc.with_library_top(P0, &library);
    sc.with_library_top(P1, &library);
    (sc.build(), oscorp, purge)
}

fn play_oscorp(runner: &mut GameRunner, oscorp: ObjectId) -> bool {
    let card_id = runner.state().objects[&oscorp].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: oscorp,
            card_id,
        })
        .is_ok()
}

/// CR 702.187a + CR 702.187c: the bare "Mayhem" line is the keyword (no cost: a land is
/// played, not cast). Discarded this turn, Oscorp is P0's land play from the graveyard; it
/// enters tapped and its "enters from a graveyard" trigger costs 2 life.
#[test]
fn oscorp_industries_is_played_from_the_graveyard_without_a_keyword_list() {
    let (mut runner, oscorp, purge) = oscorp_table(false);
    assert!(runner.state().objects[&oscorp]
        .keywords
        .iter()
        .any(|k| matches!(k, Keyword::Mayhem(_))));
    cast_and_drive(
        &mut runner,
        purge,
        Vec::new(),
        &[],
        Vec::new(),
        &mut Vec::new(),
    );
    assert_eq!(runner.state().objects[&oscorp].zone, Zone::Graveyard);
    assert!(
        play_oscorp(&mut runner, oscorp),
        "the land play is accepted"
    );
    assert_eq!(runner.state().objects[&oscorp].zone, Zone::Battlefield);
    assert!(runner.state().objects[&oscorp].tapped, "it enters tapped");
    runner.advance_until_stack_empty();
    assert_eq!(runner.life(P0), 18);
}

/// Control: in the graveyard without a discard this turn, Oscorp can't be played.
#[test]
fn oscorp_industries_not_discarded_this_turn_stays_put() {
    let (mut runner, oscorp, _) = oscorp_table(true);
    assert!(!play_oscorp(&mut runner, oscorp));
    assert_eq!(runner.state().objects[&oscorp].zone, Zone::Graveyard);
    assert_eq!(runner.life(P0), 20);
}

const BALLISTA_WIELDER: &str = "{2}{R}: This creature deals 1 damage to any target. A creature dealt damage this way can't block this turn.\nNightbound (If a player casts at least two spells during their own turn, it becomes day next turn.)";

/// Ballista Wielder (P0, with three Mountains) and an attacker of P0's; P1 holds two 1/3
/// creatures, the first shielded for `shield` damage first when `Some`.
/// Returns (runner, wielder, attacker, struck, bystander).
fn ballista_table(shield: Option<u32>) -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let wielder = sc
        .add_creature_from_oracle(P0, "Ballista Wielder", 3, 2, BALLISTA_WIELDER)
        .id();
    let attacker = sc.add_creature(P0, "Raider", 2, 2).id();
    let struck = sc.add_creature(P1, "Struck Guard", 1, 3).id();
    let bystander = sc.add_creature(P1, "Other Guard", 1, 3).id();
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let shield_spell = shield.map(|n| shield_spell(&mut sc, n));
    let mut runner = sc.build();
    if let Some(spell) = shield_spell {
        cast_and_drive(
            &mut runner,
            spell,
            vec![TargetRef::Object(struck)],
            &[],
            Vec::new(),
            &mut Vec::new(),
        );
    }
    (runner, wielder, attacker, struck, bystander)
}

/// CR 608.2c + CR 615.1a: the creature dealt 1 damage can't block this turn; the other one
/// still can.
#[test]
fn ballista_wielder_stops_the_damaged_creature_from_blocking() {
    let (mut runner, wielder, attacker, struck, bystander) = ballista_table(None);
    activate_and_drive(
        &mut runner,
        wielder,
        0,
        vec![TargetRef::Object(struck)],
        Vec::new(),
        &mut Vec::new(),
    );
    assert_eq!(runner.state().objects[&struck].damage_marked, 1);
    assert!(!engine::game::combat::can_block_pair(
        runner.state(),
        struck,
        attacker
    ));
    assert!(engine::game::combat::can_block_pair(
        runner.state(),
        bystander,
        attacker
    ));
}

/// Controls: a player target restricts no creature, and a creature whose damage is
/// prevented was not dealt damage this way, so it still blocks.
#[test]
fn ballista_wielder_leaves_undamaged_creatures_free_to_block() {
    let (mut runner, wielder, attacker, struck, bystander) = ballista_table(None);
    activate_and_drive(
        &mut runner,
        wielder,
        0,
        vec![TargetRef::Player(P1)],
        Vec::new(),
        &mut Vec::new(),
    );
    assert_eq!(runner.life(P1), 19);
    for guard in [struck, bystander] {
        assert!(engine::game::combat::can_block_pair(
            runner.state(),
            guard,
            attacker
        ));
    }

    let (mut runner, wielder, attacker, struck, _) = ballista_table(Some(1));
    activate_and_drive(
        &mut runner,
        wielder,
        0,
        vec![TargetRef::Object(struck)],
        Vec::new(),
        &mut Vec::new(),
    );
    assert_eq!(runner.state().objects[&struck].damage_marked, 0);
    assert!(engine::game::combat::can_block_pair(
        runner.state(),
        struck,
        attacker
    ));
}

const HOODED_HORROR: &str = "This creature can't be blocked as long as defending player controls the most creatures or is tied for the most.";

/// Hooded Horror (P0) plus `extra_mine` more P0 creatures attacks P1, who controls
/// `theirs` 2/2 creatures, at a three-player table where P2 controls `bystanders`.
/// Returns whether P1's first creature may block it.
fn hooded_horror_blockable(extra_mine: usize, theirs: usize, bystanders: usize) -> bool {
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let horror = sc
        .add_creature_from_oracle(P0, "Hooded Horror", 4, 4, HOODED_HORROR)
        .id();
    for i in 0..extra_mine {
        sc.add_creature(P0, &format!("Home Guard {i}"), 1, 1);
    }
    let guards: Vec<ObjectId> = (0..theirs)
        .map(|i| sc.add_creature(P1, &format!("Guard {i}"), 2, 2).id())
        .collect();
    for i in 0..bystanders {
        sc.add_creature(p2, &format!("Bystander {i}"), 1, 1);
    }
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(horror, engine::game::combat::AttackTarget::Player(P1))])
        .expect("P0 attacks");
    engine::game::combat::can_block_pair(runner.state(), guards[0], horror)
}

/// CR 509.1b + CR 508.5: the defending player leading on creatures among all players, or
/// tied, makes Hooded Horror unblockable; trailing anyone, the third player included,
/// leaves it blockable.
#[test]
fn hooded_horror_is_unblockable_while_defending_player_leads_or_ties() {
    assert!(!hooded_horror_blockable(0, 2, 0), "P1 leads 2 to 1");
    assert!(!hooded_horror_blockable(1, 2, 2), "three-way tie at 2");
    assert!(hooded_horror_blockable(2, 2, 0), "P0 leads 3 to 2");
    assert!(hooded_horror_blockable(1, 1, 0), "P0 leads 2 to 1");
    assert!(
        hooded_horror_blockable(0, 2, 3),
        "the third player leads 3 to 2"
    );
}

const EPOCHRASITE: &str =
    "This creature enters with three +1/+1 counters on it if you didn't cast it from your hand.";

/// Epochrasite's +1/+1 counters once it reaches the battlefield: cast from P0's hand when
/// `from_hand`, otherwise returned from P0's graveyard by an artifact reanimation spell.
fn epochrasite_counters(from_hand: bool) -> u32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let epochrasite = {
        let mut b = if from_hand {
            sc.add_creature_to_hand(P0, "Epochrasite", 1, 1)
        } else {
            sc.add_creature_to_graveyard(P0, "Epochrasite", 1, 1)
        };
        b.as_artifact_creature()
            .with_mana_cost(ManaCost::generic(0))
            .from_oracle_text(EPOCHRASITE);
        b.id()
    };
    let reanimate = (!from_hand).then(|| {
        spell_card(
            &mut sc,
            "Scrap Recall",
            false,
            "Return target artifact card from your graveyard to the battlefield.",
        )
    });
    let mut runner = sc.build();
    let (spell, targets) = match reanimate {
        Some(spell) => (spell, vec![TargetRef::Object(epochrasite)]),
        None => (epochrasite, Vec::new()),
    };
    cast_and_drive(
        &mut runner,
        spell,
        targets,
        &[],
        Vec::new(),
        &mut Vec::new(),
    );
    let state = runner.state();
    assert_eq!(state.objects[&epochrasite].zone, Zone::Battlefield);
    state.objects[&epochrasite]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 614.1c + CR 601.2: Epochrasite gets its three counters only when it was not cast
/// from the hand; cast from the hand it enters as a plain 1/1.
#[test]
fn epochrasite_counters_only_when_not_cast_from_hand() {
    assert_eq!(epochrasite_counters(false), 3);
    assert_eq!(epochrasite_counters(true), 0);
}

/// Play P0's turn forward to `phase`, declaring `attackers` when asked, no blocks, and
/// passing priority (which resolves anything on the stack) at every other stop.
fn play_to_phase(
    runner: &mut GameRunner,
    phase: Phase,
    attackers: &[(ObjectId, engine::game::combat::AttackTarget)],
) {
    for _ in 0..64 {
        if runner.state().phase == phase && runner.state().stack.is_empty() {
            return;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .declare_attackers(attackers)
                    .expect("P0 declares attackers");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: Vec::new(),
                    })
                    .expect("no blocks");
            }
            WaitingFor::Priority { .. } => {
                runner.pass_holding_team().expect("the holding team passes");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("never reached {phase:?}");
}

const ERG_RAIDERS: &str = "At the beginning of your end step, if this creature didn't attack this turn, it deals 2 damage to you unless it came under your control this turn.";

/// P0's life change by the end of P0's end step with Erg Raiders: stolen from P1 this turn
/// when `stolen`, declared as an attacker against P1 when `attacks`.
fn erg_raiders_life_change(stolen: bool, attacks: bool) -> i32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let owner = if stolen { P1 } else { P0 };
    let raiders = sc
        .add_creature_from_oracle(owner, "Erg Raiders", 2, 3, ERG_RAIDERS)
        .id();
    let steal = stolen.then(|| {
        spell_card(
            &mut sc,
            "Brief Claim",
            false,
            "Gain control of target creature until end of turn.",
        )
    });
    sc.with_library_top(P0, &["Filler 1", "Filler 2"]);
    sc.with_library_top(P1, &["Filler 1", "Filler 2"]);
    let mut runner = sc.build();
    if let Some(spell) = steal {
        cast_and_drive(
            &mut runner,
            spell,
            vec![TargetRef::Object(raiders)],
            &[],
            Vec::new(),
            &mut Vec::new(),
        );
        assert_eq!(runner.state().objects[&raiders].controller, P0);
    }
    let before = runner.life(P0);
    let attackers = if attacks {
        vec![(raiders, engine::game::combat::AttackTarget::Player(P1))]
    } else {
        Vec::new()
    };
    play_to_phase(&mut runner, Phase::End, &attackers);
    assert_eq!(runner.state().phase, Phase::End);
    drive(
        &mut runner,
        &mut VecDeque::new(),
        &[],
        &mut VecDeque::new(),
        &mut Vec::new(),
    );
    runner.life(P0) - before
}

/// CR 302.6 + CR 603.4: a long-held Erg Raiders that stayed home deals 2 to its controller;
/// one that came under P0's control this turn, or that attacked, deals nothing.
#[test]
fn erg_raiders_punishes_only_a_held_creature_that_stayed_home() {
    assert_eq!(erg_raiders_life_change(false, false), -2);
    assert_eq!(erg_raiders_life_change(true, false), 0);
    assert_eq!(erg_raiders_life_change(false, true), 0);
}

const KOSEI: &str = "As long as Kosei is enchanted, equipped, and has a counter on it, Kosei has \"Whenever Kosei deals combat damage to an opponent, you draw that many cards and Kosei deals that much damage to each other opponent.\"";

/// Kosei, Penitent Warlord at a three-player table: P0 enchants it with a +1/+0 Aura and
/// equips a +2/+0 Equipment, with a +1/+1 counter when `countered`, then attacks P1.
/// Returns (cards P0 drew, P1's life loss, P2's life loss).
fn kosei_attack(countered: bool) -> (usize, i32, i32) {
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    let kosei = sc
        .add_creature_from_oracle(P0, "Kosei, Penitent Warlord", 0, 5, KOSEI)
        .id();
    if countered {
        sc.with_counter(kosei, engine::types::counter::CounterType::Plus1Plus1, 1);
    }
    const MANTLE: &str = "Enchant creature\nEnchanted creature gets +1/+0.";
    let aura = sc
        .add_enchantment_to_hand_from_oracle(P0, "Battle Mantle", MANTLE)
        .with_subtypes(vec!["Aura"])
        .with_mana_cost(ManaCost::generic(0))
        .from_oracle_text_with_keywords(&["Enchant"], MANTLE)
        .id();
    let blade = sc
        .add_artifact_from_oracle(
            P0,
            "Sparring Blade",
            "Equipped creature gets +2/+0.\nEquip {0}",
        )
        .with_subtypes(vec!["Equipment"])
        .id();
    let library: Vec<String> = (1..=8).map(|i| format!("Filler {i}")).collect();
    let library: Vec<&str> = library.iter().map(String::as_str).collect();
    sc.with_library_top(P0, &library);
    let mut runner = sc.build();
    cast_and_drive(
        &mut runner,
        aura,
        vec![TargetRef::Object(kosei)],
        &[],
        Vec::new(),
        &mut Vec::new(),
    );
    activate_and_drive(
        &mut runner,
        blade,
        0,
        vec![TargetRef::Object(kosei)],
        Vec::new(),
        &mut Vec::new(),
    );
    let hand = runner.state().players[0].hand.len();
    let (p1, p2_life) = (runner.life(P1), runner.life(p2));
    play_to_phase(
        &mut runner,
        Phase::EndCombat,
        &[(kosei, engine::game::combat::AttackTarget::Player(P1))],
    );
    (
        runner.state().players[0].hand.len() - hand,
        p1 - runner.life(P1),
        p2_life - runner.life(p2),
    )
}

/// CR 301.5a + CR 303.4 + CR 122.1: enchanted, equipped and countered, Kosei's 4 combat
/// damage to P1 draws P0 four cards and deals 4 to the other opponent.
#[test]
fn kosei_with_all_three_states_draws_and_burns_the_other_opponent() {
    assert_eq!(kosei_attack(true), (4, 4, 4));
}

/// Control: without a counter the granted trigger is absent; the 3 combat damage is all.
#[test]
fn kosei_missing_a_counter_grants_nothing() {
    assert_eq!(kosei_attack(false), (0, 3, 0));
}

const NIKO_DEFIES_DESTINY: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — You gain 2 life for each foretold card you own in exile.\nII — Add {W}{U}. Spend this mana only to foretell cards or cast spells that have foretell.\nIII — Return target card with foretell from your graveyard to your hand.";

/// What Niko Defies Destiny's chapter II mana pays for, with P0 holding `card` and no lands.
/// Returns (mana in pool after the chapter, foretelling `card` is legal, casting it works).
fn niko_chapter_two_pays(foretell: bool) -> (usize, bool, bool) {
    let wu = ManaCost::Cost {
        shards: vec![
            engine::types::mana::ManaCostShard::White,
            engine::types::mana::ManaCostShard::Blue,
        ],
        generic: 0,
    };
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Upkeep);
    sc.with_library_top(P0, &["Plains", "Plains"]);
    let saga = sc
        .add_creature(P0, "Niko Defies Destiny", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .with_mana_cost(wu.clone())
        .from_oracle_text(NIKO_DEFIES_DESTINY)
        .id();
    // CR 714.3a: chapter I is behind it.
    sc.with_counter(saga, engine::types::counter::CounterType::Lore, 1);
    let mut builder =
        sc.add_spell_to_hand_from_oracle(P0, "Glimpse of Fate", true, "You gain 1 life.");
    builder.with_mana_cost(wu);
    if foretell {
        // CR 702.143a: a card with foretell, as the keyword list of a real card gives it.
        builder.with_keyword(Keyword::Foretell(ManaCost::generic(1)));
    }
    let card = builder.id();
    let mut runner = sc.build();
    // CR 714.3b: as the precombat main phase begins, chapter II triggers and resolves.
    for _ in 0..20 {
        let state = runner.state();
        if state.phase == Phase::PreCombatMain && state.stack.is_empty() {
            break;
        }
        runner.pass_holding_team().expect("the turn advances");
    }
    let pool = runner.state().players[0].mana_pool.total();
    let foretell_legal = engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::Foretell { object_id, .. } if *object_id == card));
    let card_id = runner.state().objects[&card].card_id;
    let cast = runner
        .act(GameAction::CastSpell {
            object_id: card,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
        && runner.state().objects[&card].zone == Zone::Stack;
    (pool, foretell_legal, cast)
}

/// CR 106.6 + CR 702.143a: the {W}{U} pays to foretell a card or cast a spell with foretell.
#[test]
fn niko_defies_destiny_mana_pays_for_foretell_cards() {
    assert_eq!(niko_chapter_two_pays(true), (2, true, true));
}

/// Control: a spell without foretell can't spend it.
#[test]
fn niko_defies_destiny_mana_refuses_other_spells() {
    assert_eq!(niko_chapter_two_pays(false), (2, false, false));
}

const FROM_FATHER_TO_SON: &str = "Search your library for a Vehicle card, reveal it, and put it into your hand. If this spell was cast from a graveyard, put that card onto the battlefield instead. Then shuffle.\nFlashback {4}{W}{W}{W} (You may cast this card from your graveyard for its flashback cost. Then exile it.)";

/// From Father to Son, cast from P0's hand or (by flashback, with seven Plains) from P0's
/// graveyard, finding a Vehicle whose enters trigger gains P0 3 life.
/// Returns (the Vehicle's zone, P0's life gained).
fn from_father_to_son(from_graveyard: bool) -> (Zone, i32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let spell = if from_graveyard {
        for _ in 0..7 {
            sc.add_basic_land(P0, ManaColor::White);
        }
        sc.add_spell_to_graveyard(P0, "From Father to Son", false)
            .with_mana_cost(ManaCost::generic(1))
            .from_oracle_text_with_keywords(&["Flashback"], FROM_FATHER_TO_SON)
            .id()
    } else {
        sc.add_spell_to_hand_from_oracle(P0, "From Father to Son", false, FROM_FATHER_TO_SON)
            .with_mana_cost(ManaCost::generic(0))
            .id()
    };
    let vehicle = sc
        .add_creature_to_library_top(P0, "Welcome Skiff", 3, 3)
        .as_artifact()
        .with_subtypes(vec!["Vehicle"])
        .from_oracle_text("When this Vehicle enters, you gain 3 life.\nCrew 1")
        .id();
    sc.with_library_top(P0, &["Plains", "Plains"]);
    let mut runner = sc.build();
    let life = runner.life(P0);
    let mut cast = runner.cast(spell).search_first_legal();
    if from_graveyard {
        cast = cast.casting_variant(engine::types::game_state::CastingVariant::Flashback);
    }
    let zone = cast.resolve().zone_of(vehicle);
    drive(
        &mut runner,
        &mut VecDeque::new(),
        &[],
        &mut VecDeque::new(),
        &mut Vec::new(),
    );
    (zone, runner.life(P0) - life)
}

/// CR 608.2c + CR 701.23a: cast from hand, the Vehicle goes straight to hand — it never
/// enters the battlefield, so its enters trigger never fires.
#[test]
fn from_father_to_son_from_hand_never_puts_the_vehicle_onto_the_battlefield() {
    assert_eq!(from_father_to_son(false), (Zone::Hand, 0));
}

/// Control: cast from the graveyard, the override puts it onto the battlefield.
#[test]
fn from_father_to_son_from_graveyard_puts_the_vehicle_onto_the_battlefield() {
    assert_eq!(from_father_to_son(true), (Zone::Battlefield, 3));
}

// --- Tomik, Distinguished Advokist ---------------------------------------------

const TOMIK: &str = "Flying\nLands on the battlefield and land cards in graveyards can't be the targets of spells or abilities your opponents control.\nYour opponents can't play land cards from graveyards.";

struct TomikBoard {
    runner: GameRunner,
    caster_land: ObjectId,
    other_land: ObjectId,
    graveyard_land: ObjectId,
    graveyard_creature: ObjectId,
}

/// Three players, each with a land on the battlefield; `caster` has a land card
/// and a creature card in its graveyard and holds priority in its main phase.
/// P0 controls Tomik when `tomik`.
fn tomik_board(
    tomik: bool,
    caster: PlayerId,
    spell_oracle: Option<&str>,
) -> (TomikBoard, Option<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    if tomik {
        sc.add_creature_from_oracle(P0, "Tomik, Distinguished Advokist", 2, 3, TOMIK);
    }
    let others: Vec<PlayerId> = [P0, P1, PlayerId(2)]
        .into_iter()
        .filter(|p| *p != caster)
        .collect();
    let caster_land = sc.add_land(caster, "Caster Plains").id();
    let other_land = sc.add_land(others[0], "Other Plains").id();
    sc.add_land(others[1], "Third Plains");
    let graveyard_land = sc.add_land_to_graveyard(caster, "Buried Plains").id();
    let graveyard_creature = sc
        .add_creature_to_graveyard(caster, "Buried Bear", 2, 2)
        .id();
    let spell = spell_oracle.map(|oracle| {
        sc.add_spell_to_hand_from_oracle(caster, "Probe Spell", true, oracle)
            .with_mana_cost(ManaCost::generic(0))
            .id()
    });
    let mut runner = sc.build();
    runner.state_mut().active_player = caster;
    runner.state_mut().priority_player = caster;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: caster };
    engine::game::layers::flush_layers(runner.state_mut());
    (
        TomikBoard {
            runner,
            caster_land,
            other_land,
            graveyard_land,
            graveyard_creature,
        },
        spell,
    )
}

/// The targets `caster`'s spell is offered (a lone legal target is chosen on
/// announcement); empty when the cast is refused for want of a legal target.
fn tomik_offered(tomik: bool, caster: PlayerId, oracle: &str) -> (TomikBoard, Vec<TargetRef>) {
    let (mut board, spell) = tomik_board(tomik, caster, Some(oracle));
    let spell = spell.expect("the spell is in hand");
    let card_id = board.runner.state().objects[&spell].card_id;
    let cast = board.runner.act(GameAction::CastSpell {
        object_id: spell,
        card_id,
        targets: vec![],
        payment_mode: CastPaymentMode::Auto,
    });
    let offered = match (cast, board.runner.state().waiting_for.clone()) {
        (Ok(_), WaitingFor::TargetSelection { target_slots, .. }) => {
            target_slots[0].legal_targets.clone()
        }
        // A lone legal target is chosen on announcement: the spell is already on
        // the stack with it.
        (Ok(_), _) => board
            .runner
            .state()
            .stack
            .back()
            .and_then(|entry| entry.ability())
            .map(|ability| ability.targets.clone())
            .unwrap_or_default(),
        (Err(_), _) => Vec::new(),
    };
    (board, offered)
}

const DESTROY_LAND: &str = "Destroy target land.";
const RECLAIM_CARD: &str = "Put target card from your graveyard on top of your library.";

/// CR 115.1a + CR 109.5: with Tomik out, no opponent's spell can target a land
/// on the battlefield — its own, Tomik's controller's, or a third player's.
#[test]
fn tomik_opponents_spells_cant_target_lands_on_the_battlefield() {
    let (_, offered) = tomik_offered(true, P1, DESTROY_LAND);
    assert_eq!(offered, Vec::<TargetRef>::new());
}

/// Control: without Tomik the same spell targets every land.
#[test]
fn without_tomik_lands_are_targetable() {
    let (board, offered) = tomik_offered(false, P1, DESTROY_LAND);
    assert!(offered.contains(&TargetRef::Object(board.caster_land)));
    assert!(offered.contains(&TargetRef::Object(board.other_land)));
    assert_eq!(offered.len(), 3);
}

/// Control: Tomik's controller is not an opponent, so their spells still
/// target lands.
#[test]
fn tomiks_controller_still_targets_lands() {
    let (board, offered) = tomik_offered(true, P0, DESTROY_LAND);
    assert!(offered.contains(&TargetRef::Object(board.other_land)));
    assert_eq!(offered.len(), 3);
}

/// CR 115.1a + CR 109.2: a land card in a graveyard can't be targeted by an
/// opponent's spell; a creature card in the same graveyard still can.
#[test]
fn tomik_protects_land_cards_in_graveyards_only() {
    let (board, offered) = tomik_offered(true, P1, RECLAIM_CARD);
    assert_eq!(
        offered,
        vec![TargetRef::Object(board.graveyard_creature)],
        "only the creature card is offered"
    );
    let (board, offered) = tomik_offered(true, P0, RECLAIM_CARD);
    assert!(
        offered.contains(&TargetRef::Object(board.graveyard_land)),
        "Tomik's controller targets their own land card: {offered:?}"
    );
}

const CRUCIBLE: &str = "You may play lands from your graveyard.";

fn opponent_offered_graveyard_land(tomik: bool) -> bool {
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    if tomik {
        sc.add_creature_from_oracle(P0, "Tomik, Distinguished Advokist", 2, 3, TOMIK);
    }
    sc.add_artifact_from_oracle(P1, "Crucible of Worlds", CRUCIBLE);
    let land = sc.add_land_to_graveyard(P1, "Forest").id();
    let mut runner = sc.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    engine::game::layers::flush_layers(runner.state_mut());
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(
            |action| matches!(action, GameAction::PlayLand { object_id, .. } if *object_id == land),
        )
}

/// CR 101.2: Tomik stops an opponent's Crucible of Worlds land play from the
/// graveyard; without Tomik the play is offered.
#[test]
fn tomik_stops_opponents_playing_lands_from_graveyards() {
    assert!(!opponent_offered_graveyard_land(true));
    assert!(opponent_offered_graveyard_land(false));
}

#[test]
fn tomik_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Tomik, Distinguished Advokist",
            &["Flying"],
            &["Legendary", "Creature"],
            &["Human", "Advisor"],
            TOMIK
        ),
        Vec::<String>::new()
    );
}
