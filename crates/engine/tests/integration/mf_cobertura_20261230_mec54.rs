//! MagicFinder coverage, lane C (mec54): cards from the marcadas-C triage
//! played through the engine with their real Oracle text, each beside a
//! control case, on a three-player table where the text names a player.

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::merge::MergeSide;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{ChosenAttribute, TargetRef};
use engine::types::actions::{AlternativeCastDecision, GameAction};
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::{PlayerCounterKind, PlayerId};
use engine::types::statics::StaticMode;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

// ---------------------------------------------------------------------------
// Assault Suit
// ---------------------------------------------------------------------------

const ASSAULT_SUIT: &str = "Equipped creature gets +2/+2, has haste, can't attack you or planeswalkers you control, and can't be sacrificed.\nAt the beginning of each opponent's upkeep, you may have that player gain control of equipped creature until end of turn. If you do, untap it.\nEquip {3}";

struct SuitBoard {
    runner: GameRunner,
    suited: ObjectId,
    plain: ObjectId,
    walker: ObjectId,
}

/// Three players, P0's combat. P1 controls Assault Suit, attached to a
/// creature P0 controls (the state after the suit's upkeep trigger handed it
/// over), and a planeswalker. P0 also has an unequipped creature.
fn suit_board() -> SuitBoard {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::BeginCombat);
    let suit = scenario
        .add_artifact_from_oracle(P1, "Assault Suit", ASSAULT_SUIT)
        .with_subtypes(vec!["Equipment"])
        .id();
    let suited = scenario.add_creature(P0, "Suited", 2, 2).id();
    let plain = scenario.add_creature(P0, "Plain", 2, 2).id();
    let walker = scenario
        .add_planeswalker_from_oracle(P1, "Walker", "Walker", 4, "")
        .id();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&suit).unwrap().attached_to = Some(AttachTarget::Object(suited));
        state
            .objects
            .get_mut(&suited)
            .unwrap()
            .attachments
            .push(suit);
        state.layers_dirty.mark_full();
    }
    SuitBoard {
        runner,
        suited,
        plain,
        walker,
    }
}

/// CR 508.1c: the equipped creature can't attack the suit's controller nor a
/// planeswalker that player controls; another opponent is a legal target.
#[test]
fn assault_suit_equipped_creature_cant_attack_the_suits_controller() {
    let mut board = suit_board();
    assert!(
        board
            .runner
            .declare_attackers(&[(board.suited, AttackTarget::Player(P1))])
            .is_err(),
        "the suit's controller can't be attacked by the equipped creature"
    );
    let mut board = suit_board();
    assert!(
        board
            .runner
            .declare_attackers(&[(board.suited, AttackTarget::Planeswalker(board.walker))])
            .is_err(),
        "nor a planeswalker the suit's controller controls"
    );
    let mut board = suit_board();
    board
        .runner
        .declare_attackers(&[(board.suited, AttackTarget::Player(P2))])
        .expect("another opponent can be attacked");
}

/// Control: the unequipped creature on the same board attacks the suit's
/// controller freely.
#[test]
fn assault_suit_leaves_an_unequipped_creature_free_to_attack() {
    let mut board = suit_board();
    board
        .runner
        .declare_attackers(&[(board.plain, AttackTarget::Player(P1))])
        .expect("the restriction is on the equipped creature only");
}

// ---------------------------------------------------------------------------
// Archivist of Gondor
// ---------------------------------------------------------------------------

const ARCHIVIST_OF_GONDOR: &str = "When your commander deals combat damage to a player, if there is no monarch, you become the monarch.\nAt the beginning of the monarch's end step, that player draws a card.";

/// Three players, P0's postcombat main with Archivist of Gondor; `monarch`
/// holds the designation. Plays P0's turn up to cleanup and returns the cards
/// each player drew.
fn archivist_end_step(monarch: Option<PlayerId>) -> [usize; 3] {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PostCombatMain);
    scenario.add_creature_from_oracle(P0, "Archivist of Gondor", 2, 3, ARCHIVIST_OF_GONDOR);
    for player in [P0, P1, P2] {
        for n in 0..4 {
            scenario.add_card_to_library_top(player, &format!("Card {n}"));
        }
    }
    let mut runner = scenario.build();
    runner.state_mut().monarch = monarch;
    let hands = |runner: &GameRunner| {
        runner
            .state()
            .players
            .iter()
            .map(|p| p.hand.len())
            .collect::<Vec<_>>()
    };
    let before = hands(&runner);
    for _ in 0..40 {
        let state = runner.state();
        if state.active_player != P0 || state.phase == Phase::Cleanup {
            break;
        }
        match &state.waiting_for {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            // The monarch rule and Archivist trigger together; either order.
            WaitingFor::OrderTriggers { triggers, .. } => {
                let order = (0..triggers.len()).collect();
                runner
                    .act(GameAction::OrderTriggers { order })
                    .expect("order");
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    let after = hands(&runner);
    [0, 1, 2].map(|i| after[i] - before[i])
}

/// CR 603.2b + CR 725.2: in the monarch's end step the monarch draws twice,
/// once from the monarch rule and once from Archivist of Gondor.
#[test]
fn archivist_of_gondor_gives_the_monarch_an_extra_card_in_their_end_step() {
    assert_eq!(archivist_end_step(Some(P0)), [2, 0, 0]);
}

/// Control: P0's end step is not the monarch's when another player holds the
/// designation, nor when nobody does, so nothing is drawn.
#[test]
fn archivist_of_gondor_ignores_an_end_step_that_is_not_the_monarchs() {
    assert_eq!(archivist_end_step(Some(P1)), [0, 0, 0]);
    assert_eq!(archivist_end_step(None), [0, 0, 0]);
}

// ---------------------------------------------------------------------------
// Swift Reconfiguration
// ---------------------------------------------------------------------------

const SWIFT_RECONFIGURATION: &str = "Flash\nEnchant creature or Vehicle\nEnchanted permanent is a Vehicle artifact with crew 5 and it loses all other card types. (It's not a creature unless it's crewed.)";

fn crew_5() -> Keyword {
    Keyword::Crew {
        power: 5,
        once_per_turn: None,
    }
}

/// P0's main phase: Swift Reconfiguration on P0's Bear, plus Ox (5 power) and
/// Pup (2 power) to crew with. Returns the runner, the Bear, the Ox and the Pup.
fn reconfigured_bear() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let aura = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Swift Reconfiguration", "")
        .with_subtypes(vec!["Aura"])
        // The card-data pipeline hands the parser MTGJSON's keyword names in
        // lowercase.
        .from_oracle_text_with_keywords(&["flash", "enchant"], SWIFT_RECONFIGURATION)
        .id();
    let bear = scenario.add_creature(P0, "Bear", 3, 3).id();
    let ox = scenario.add_creature(P0, "Ox", 5, 5).id();
    let pup = scenario.add_creature(P0, "Pup", 2, 2).id();
    let mut runner = scenario.build();
    runner.cast(aura).target_object(bear).commit();
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&aura].attached_to,
        Some(AttachTarget::Object(bear))
    );
    (runner, bear, ox, pup)
}

/// CR 205.1a + CR 702.122a: the enchanted creature becomes a noncreature
/// Vehicle artifact with crew 5, and crewing it with 5 power makes it a
/// creature again.
#[test]
fn swift_reconfiguration_makes_a_vehicle_with_crew_5() {
    let (mut runner, bear, ox, _) = reconfigured_bear();
    let obj = &runner.state().objects[&bear];
    assert_eq!(obj.card_types.core_types, vec![CoreType::Artifact]);
    assert!(obj.card_types.subtypes.iter().any(|s| s == "Vehicle"));
    assert!(obj.keywords.contains(&crew_5()));

    runner
        .act(GameAction::CrewVehicle {
            vehicle_id: bear,
            creature_ids: vec![],
        })
        .expect("the granted crew ability is activatable");
    runner
        .act(GameAction::CrewVehicle {
            vehicle_id: bear,
            creature_ids: vec![ox],
        })
        .expect("5 power crews it");
    runner.advance_until_stack_empty();
    let obj = &runner.state().objects[&bear];
    assert!(obj.card_types.core_types.contains(&CoreType::Creature));
}

/// Control: crew 5 is not met by 2 power.
#[test]
fn swift_reconfiguration_crew_needs_5_power() {
    let (mut runner, bear, _, pup) = reconfigured_bear();
    runner
        .act(GameAction::CrewVehicle {
            vehicle_id: bear,
            creature_ids: vec![],
        })
        .expect("the granted crew ability is activatable");
    assert!(runner
        .act(GameAction::CrewVehicle {
            vehicle_id: bear,
            creature_ids: vec![pup],
        })
        .is_err());
}

// ---------------------------------------------------------------------------
// Imposter Mech
// ---------------------------------------------------------------------------

const IMPOSTER_MECH: &str = "You may have this Vehicle enter as a copy of a creature an opponent controls, except it's a Vehicle artifact with crew 3 and it loses all other card types.\nCrew 3";

/// CR 707.9b + CR 702.122a: Imposter Mech enters as a copy of an opponent's
/// creature that is a noncreature Vehicle artifact with crew 3. Control: the
/// caster's own creature is not offered as the original.
#[test]
fn imposter_mech_copies_an_opponents_creature_as_a_crew_3_vehicle() {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let brute = scenario.add_creature(P1, "Brute", 4, 4).id();
    let other = scenario.add_creature(P2, "Other", 1, 1).id();
    let mine = scenario.add_creature(P0, "Mine", 2, 2).id();
    let mech = scenario
        .add_artifact_to_hand_from_oracle(P0, "Imposter Mech", IMPOSTER_MECH)
        .with_subtypes(vec!["Vehicle"])
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&mech].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: mech,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Imposter Mech");
    runner.advance_until_stack_empty();
    let WaitingFor::ReplacementChoice { .. } = &runner.state().waiting_for else {
        panic!(
            "expected the optional copy, got {:?}",
            runner.state().waiting_for
        );
    };
    runner
        .act(GameAction::ChooseReplacement { index: 0 })
        .expect("accept the copy");
    let WaitingFor::CopyTargetChoice { valid_targets, .. } = &runner.state().waiting_for else {
        panic!(
            "expected the copy choice, got {:?}",
            runner.state().waiting_for
        );
    };
    assert!(valid_targets.contains(&brute));
    assert!(valid_targets.contains(&other));
    assert!(!valid_targets.contains(&mine));
    runner
        .act(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(brute)),
        })
        .expect("copy Brute");
    runner.advance_until_stack_empty();

    let obj = &runner.state().objects[&mech];
    assert_eq!(obj.name, "Brute");
    assert_eq!(obj.card_types.core_types, vec![CoreType::Artifact]);
    assert!(obj.card_types.subtypes.iter().any(|s| s == "Vehicle"));
    assert!(obj.keywords.contains(&Keyword::Crew {
        power: 3,
        once_per_turn: None,
    }));
}

// ---------------------------------------------------------------------------
// Cephalid Facetaker
// ---------------------------------------------------------------------------

const CEPHALID_FACETAKER: &str = "This creature can't be blocked.\nAt the beginning of combat on your turn, you may have this creature become a copy of another target creature until end of turn, except it's 1/4 and has \"This creature can't be blocked.\"";

/// Three players, P0's main phase. P0 has Cephalid Facetaker and Bruiser (a
/// vanilla 5/5); P1 has Wall. Facetaker's combat trigger copies Bruiser, then
/// both attack P1 and the game waits for P1's blocks. Returns the runner,
/// Facetaker, Bruiser and Wall.
fn facetaker_attack() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let bruiser = scenario.add_creature(P0, "Bruiser", 5, 5).id();
    let facetaker = scenario
        .add_creature_from_oracle(P0, "Cephalid Facetaker", 1, 4, CEPHALID_FACETAKER)
        .id();
    let wall = scenario.add_creature(P1, "Wall", 0, 6).id();
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    for _ in 0..64 {
        match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(bruiser)),
                    })
                    .expect("target Bruiser");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept the copy");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    let state = runner.state();
    assert_eq!(state.objects[&facetaker].name, "Bruiser");
    assert_eq!(state.objects[&facetaker].power, Some(1));
    assert_eq!(state.objects[&facetaker].toughness, Some(4));
    runner
        .declare_attackers(&[
            (facetaker, AttackTarget::Player(P1)),
            (bruiser, AttackTarget::Player(P1)),
        ])
        .expect("both attack P1");
    for _ in 0..16 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    (runner, facetaker, bruiser, wall)
}

/// CR 707.9a + CR 509.1b: the copy keeps "This creature can't be blocked."
/// from the exception, so Wall can't block it.
#[test]
fn cephalid_facetaker_copy_cant_be_blocked() {
    let (mut runner, facetaker, _, wall) = facetaker_attack();
    assert!(runner.declare_blockers(&[(wall, facetaker)]).is_err());
}

/// Control: the creature it copied has no such ability and is blockable.
#[test]
fn cephalid_facetaker_leaves_the_copied_creature_blockable() {
    let (mut runner, _, bruiser, wall) = facetaker_attack();
    runner
        .declare_blockers(&[(wall, bruiser)])
        .expect("Bruiser can be blocked");
}

// ---------------------------------------------------------------------------
// Molten Disaster
// ---------------------------------------------------------------------------

const MOLTEN_DISASTER: &str = "Kicker {R} (You may pay an additional {R} as you cast this spell.)\nIf this spell was kicked, it has split second. (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)\nMolten Disaster deals X damage to each creature without flying and each player.";

fn red(count: usize) -> Vec<ManaUnit> {
    (0..count)
        .map(|_| ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]))
        .collect()
}

/// Three players. P0 casts Molten Disaster for X = 1, kicked or not, and
/// passes priority; P1 then tries to respond with Lightning Bolt. Returns
/// whether the response was allowed.
fn respond_to_molten_disaster(kicked: bool) -> bool {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let disaster = scenario
        .add_spell_to_hand_from_oracle(P0, "Molten Disaster", false, "")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Red, ManaCostShard::Red],
            generic: 0,
        })
        // The card-data pipeline hands the parser MTGJSON's keyword names in
        // lowercase.
        .from_oracle_text_with_keywords(&["kicker"], MOLTEN_DISASTER)
        .id();
    let bolt = scenario.add_bolt_to_hand(P1);
    scenario.with_mana_pool(P0, red(4));
    scenario.with_mana_pool(P1, red(1));
    let mut runner = scenario.build();
    let cast = runner.cast(disaster).x(1);
    let cast = if kicked {
        cast.accept_optional()
    } else {
        cast.decline_optional()
    };
    cast.commit();
    assert_eq!(
        runner.state().stack.len(),
        1,
        "Molten Disaster is on the stack"
    );
    runner.act(GameAction::PassPriority).expect("P0 passes");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { player } if player == P1
    ));
    let card_id = runner.state().objects[&bolt].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: bolt,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

/// CR 702.33d + CR 702.61a: kicked, Molten Disaster has split second, so no
/// player can cast a spell in response.
#[test]
fn kicked_molten_disaster_has_split_second() {
    assert!(!respond_to_molten_disaster(true));
}

/// Control: unkicked, it has no split second and P1 may respond.
#[test]
fn unkicked_molten_disaster_can_be_responded_to() {
    assert!(respond_to_molten_disaster(false));
}

// ---------------------------------------------------------------------------
// Radiance continuous fan-out (Surge of Zeal, Wojek Siren, Bathe in Light)
// ---------------------------------------------------------------------------

const SURGE_OF_ZEAL: &str = "Radiance — Target creature and each other creature that shares a color with it gain haste until end of turn.";
const WOJEK_SIREN: &str = "Radiance — Target creature and each other creature that shares a color with it get +1/+1 until end of turn.";
const BATHE_IN_LIGHT: &str = "Radiance — Choose a color. Target creature and each other creature that shares a color with it gain protection from the chosen color until end of turn.";

/// Three players' creatures: P0's red target and red kin, P1's red-blue rival
/// (shares red), P0's green creature and P2's green creature.
struct RadianceBoard {
    runner: GameRunner,
    spell: ObjectId,
    red_target: ObjectId,
    red_kin: ObjectId,
    red_blue_rival: ObjectId,
    green_mine: ObjectId,
    green_far: ObjectId,
    black_source: ObjectId,
}

fn radiance_board(name: &str, oracle: &str) -> RadianceBoard {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let red_target = scenario
        .add_creature(P0, "Red Target", 2, 2)
        .with_color(vec![ManaColor::Red])
        .id();
    let red_kin = scenario
        .add_creature(P0, "Red Kin", 2, 2)
        .with_color(vec![ManaColor::Red])
        .id();
    let red_blue_rival = scenario
        .add_creature(P1, "Red-Blue Rival", 2, 2)
        .with_color(vec![ManaColor::Red, ManaColor::Blue])
        .id();
    let green_mine = scenario
        .add_creature(P0, "Green Mine", 2, 2)
        .with_color(vec![ManaColor::Green])
        .id();
    let green_far = scenario
        .add_creature(P2, "Green Far", 2, 2)
        .with_color(vec![ManaColor::Green])
        .id();
    let black_source = scenario
        .add_creature(P2, "Black Source", 1, 1)
        .with_color(vec![ManaColor::Black])
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, name, true, "")
        .from_oracle_text_with_keywords(&[], oracle)
        .id();
    RadianceBoard {
        runner: scenario.build(),
        spell,
        red_target,
        red_kin,
        red_blue_rival,
        green_mine,
        green_far,
        black_source,
    }
}

fn has(runner: &GameRunner, id: ObjectId, keyword: &Keyword) -> bool {
    engine::game::keywords::has_keyword(&runner.state().objects[&id], keyword)
}

/// CR 207.2c + CR 611.2c: the target and every other creature sharing a color
/// with it — whoever controls it — gain haste; creatures of other colors don't.
#[test]
fn surge_of_zeal_hastes_the_target_and_every_creature_sharing_its_color() {
    let mut board = radiance_board("Surge of Zeal", SURGE_OF_ZEAL);
    board
        .runner
        .cast(board.spell)
        .target_object(board.red_target)
        .resolve();
    let r = &board.runner;
    assert!(has(r, board.red_target, &Keyword::Haste));
    assert!(has(r, board.red_kin, &Keyword::Haste));
    assert!(has(r, board.red_blue_rival, &Keyword::Haste));
    assert!(!has(r, board.green_mine, &Keyword::Haste));
    assert!(!has(r, board.green_far, &Keyword::Haste));
}

/// Control: aimed at a green creature, only the green creatures gain haste.
#[test]
fn surge_of_zeal_aimed_at_green_leaves_the_red_creatures_alone() {
    let mut board = radiance_board("Surge of Zeal", SURGE_OF_ZEAL);
    board
        .runner
        .cast(board.spell)
        .target_object(board.green_mine)
        .resolve();
    let r = &board.runner;
    assert!(has(r, board.green_mine, &Keyword::Haste));
    assert!(has(r, board.green_far, &Keyword::Haste));
    assert!(!has(r, board.red_target, &Keyword::Haste));
    assert!(!has(r, board.red_kin, &Keyword::Haste));
    assert!(!has(r, board.red_blue_rival, &Keyword::Haste));
}

/// CR 611.2a: each creature gets +1/+1 once — the target is not pumped a second
/// time by the fan-out — and a creature of another color is unchanged.
#[test]
fn wojek_siren_pumps_the_target_once_and_its_color_sharers() {
    let mut board = radiance_board("Wojek Siren", WOJEK_SIREN);
    board
        .runner
        .cast(board.spell)
        .target_object(board.red_target)
        .resolve();
    let pt = |id: ObjectId| {
        let obj = &board.runner.state().objects[&id];
        (obj.power, obj.toughness)
    };
    assert_eq!(pt(board.red_target), (Some(3), Some(3)));
    assert_eq!(pt(board.red_kin), (Some(3), Some(3)));
    assert_eq!(pt(board.red_blue_rival), (Some(3), Some(3)));
    assert_eq!(pt(board.green_mine), (Some(2), Some(2)));
    assert_eq!(pt(board.green_far), (Some(2), Some(2)));
}

/// CR 702.16b: one color choice protects the target and every creature
/// sharing a color with it from that color; a green creature stays exposed.
#[test]
fn bathe_in_light_protects_the_target_and_its_color_sharers_from_the_chosen_color() {
    let mut board = radiance_board("Bathe in Light", BATHE_IN_LIGHT);
    board
        .runner
        .cast(board.spell)
        .target_object(board.red_target)
        .choose_option("Black")
        .resolve();
    let r = &board.runner;
    let source = &r.state().objects[&board.black_source];
    let protected = |id: ObjectId| {
        engine::game::keywords::protection_prevents_from(r.state(), &r.state().objects[&id], source)
    };
    assert!(
        protected(board.red_target),
        "{:?}",
        r.state().objects[&board.red_target].keywords
    );
    assert!(protected(board.red_kin));
    assert!(protected(board.red_blue_rival));
    assert!(!protected(board.green_mine));
    assert!(!protected(board.green_far));
}

const INCITE_HYSTERIA: &str = "Radiance — Until end of turn, target creature and each other creature that shares a color with it gain \"This creature can't block.\"";

/// CR 611.2c: the quoted "can't block" ability reaches the target and every
/// creature sharing a color with it, and no creature of another color.
#[test]
fn incite_hysteria_stops_the_target_and_its_color_sharers_from_blocking() {
    let mut board = radiance_board("Incite Hysteria", INCITE_HYSTERIA);
    board
        .runner
        .cast(board.spell)
        .target_object(board.red_target)
        .resolve();
    let r = &board.runner;
    let cant_block = |id: ObjectId| {
        r.state().objects[&id]
            .static_definitions
            .iter_all()
            .any(|def| def.mode == StaticMode::CantBlock)
    };
    assert!(cant_block(board.red_target));
    assert!(cant_block(board.red_kin));
    assert!(cant_block(board.red_blue_rival));
    assert!(!cant_block(board.green_mine));
    assert!(!cant_block(board.green_far));
}

// ---------------------------------------------------------------------------
// Mr. Foxglove
// ---------------------------------------------------------------------------

const MR_FOXGLOVE: &str = "Lifelink\nWhenever Mr. Foxglove attacks, draw cards equal to the number of cards in defending player's hand minus the number of cards in your hand. If you didn't draw cards this way, you may put a creature card from your hand onto the battlefield.";

/// Three players. P0 holds one creature card (Hand Beast) and attacks P1
/// with Mr. Foxglove while P1 holds `defender_hand` cards; the attack trigger
/// resolves, accepting every optional prompt and picking Hand Beast. Returns
/// the runner and Hand Beast.
fn foxglove_attack(defender_hand: usize) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let foxglove = scenario
        .add_creature_from_oracle(P0, "Mr. Foxglove", 3, 5, MR_FOXGLOVE)
        .id();
    let beast = scenario.add_creature_to_hand(P0, "Hand Beast", 4, 4).id();
    for i in 0..defender_hand {
        scenario.add_card_to_hand(P1, &format!("Defender Card {i}"));
    }
    for i in 0..5 {
        scenario.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .declare_attackers(&[(foxglove, AttackTarget::Player(P1))])
        .expect("Foxglove attacks P1");
    for _ in 0..64 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept");
            }
            WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(beast)),
                    })
                    .expect("pick Hand Beast");
            }
            WaitingFor::EffectZoneChoice { cards, .. } => {
                let chosen = if cards.contains(&beast) {
                    vec![beast]
                } else {
                    Vec::new()
                };
                runner
                    .act(GameAction::SelectCards { cards: chosen })
                    .expect("pick Hand Beast");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert!(
        runner.state().stack.is_empty(),
        "{:?}",
        runner.state().waiting_for
    );
    (runner, beast)
}

/// CR 608.2c: P1's hand (1 card) minus P0's (1 card) is 0, so nothing is drawn
/// and P0 may put the creature card onto the battlefield.
#[test]
fn mr_foxglove_puts_a_creature_onto_the_battlefield_when_it_drew_nothing() {
    let (runner, beast) = foxglove_attack(1);
    assert_eq!(runner.state().objects[&beast].zone, Zone::Battlefield);
    assert_eq!(runner.state().players[0].hand.len(), 0);
}

/// Control: P1 holds 4 cards, so P0 draws 3 and the creature card stays in hand.
#[test]
fn mr_foxglove_keeps_the_creature_in_hand_after_drawing() {
    let (runner, beast) = foxglove_attack(4);
    assert_eq!(runner.state().objects[&beast].zone, Zone::Hand);
    assert_eq!(runner.state().players[0].hand.len(), 4);
}

// ---------------------------------------------------------------------------
// Dream Cache
// ---------------------------------------------------------------------------

const DREAM_CACHE: &str = "Draw three cards, then put two cards from your hand both on top of your library or both on the bottom of your library.";

/// P0 casts Dream Cache over a five-card library, takes the branch at
/// `branch` (0 = top, 1 = bottom) and puts back the first two drawn cards.
/// Returns the runner and the two cards put back.
fn dream_cache(branch: usize) -> (GameRunner, Vec<ObjectId>) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..5 {
        scenario.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    scenario.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]))
            .collect(),
    );
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Dream Cache", true, DREAM_CACHE)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    let mut chosen = Vec::new();
    let mut offered_branches = 0;
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseOneOfBranch { branches, .. } => {
                offered_branches = branches.len();
                runner
                    .act(GameAction::ChooseBranch { index: branch })
                    .expect("choose the library end");
            }
            WaitingFor::EffectZoneChoice { cards, .. } => {
                chosen = cards.iter().take(2).copied().collect();
                runner
                    .act(GameAction::SelectCards {
                        cards: chosen.clone(),
                    })
                    .expect("put two cards back");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert_eq!(offered_branches, 2, "the top-or-bottom choice is offered");
    assert_eq!(chosen.len(), 2, "two cards are put back");
    (runner, chosen)
}

/// CR 401.4 + CR 608.2d: choosing the top puts both cards on top.
#[test]
fn dream_cache_puts_both_cards_on_top_when_top_is_chosen() {
    let (runner, chosen) = dream_cache(0);
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();
    assert_eq!(library.len(), 4);
    assert!(
        chosen.iter().all(|id| library[..2].contains(id)),
        "{library:?}"
    );
    assert_eq!(runner.state().players[0].hand.len(), 1);
}

/// CR 401.4 + CR 608.2d: choosing the bottom puts both cards on the bottom.
#[test]
fn dream_cache_puts_both_cards_on_the_bottom_when_bottom_is_chosen() {
    let (runner, chosen) = dream_cache(1);
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();
    assert_eq!(library.len(), 4);
    assert!(
        chosen.iter().all(|id| library[2..].contains(id)),
        "{library:?}"
    );
    assert_eq!(runner.state().players[0].hand.len(), 1);
}

// ---------------------------------------------------------------------------
// Illuna, Apex of Wishes
// ---------------------------------------------------------------------------

const ILLUNA: &str = "Mutate {3}{R/G}{U}{U} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nFlying, trample\nWhenever this creature mutates, exile cards from the top of your library until you exile a nonland permanent card. Put that card onto the battlefield or into your hand.";

/// Three players. P0 mutates Illuna onto a Beast; its library holds a land on
/// top of a creature card. The mutate trigger exiles the land, then the
/// creature, and P0 takes the branch at `branch` (0 = battlefield, 1 = hand).
/// Returns the runner, the creature card found and the land exiled first.
fn illuna_mutates(branch: usize) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let found = scenario
        .add_creature_to_library_top(P0, "Deep Beast", 5, 5)
        .id();
    let land = scenario.add_land_to_library_top(P0, "Top Land").id();
    let host = scenario
        .add_creature(P0, "Host Beast", 2, 2)
        .with_subtypes(vec!["Beast"])
        .id();
    let illuna = scenario
        .add_creature_to_hand_from_oracle(P0, "Illuna, Apex of Wishes", 6, 6, ILLUNA)
        .from_oracle_text_with_keywords(&["Mutate"], ILLUNA)
        .with_subtypes(vec!["Beast", "Elemental", "Dinosaur"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                ManaCostShard::Green,
                ManaCostShard::Blue,
                ManaCostShard::Blue,
            ],
            generic: 2,
        })
        .id();
    let mut runner = scenario.build();
    {
        let pool = &mut runner.state_mut().players[0].mana_pool;
        for mana in [
            ManaType::Green,
            ManaType::Blue,
            ManaType::Blue,
            ManaType::Blue,
            ManaType::Blue,
            ManaType::Blue,
        ] {
            pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
        }
    }
    runner
        .cast(illuna)
        .alternative_cast(AlternativeCastDecision::Alternative)
        .target_object(host)
        .commit();
    let mut offered_branches = 0;
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::MutateMergeChoice { .. } => {
                runner
                    .act(GameAction::ChooseMutateMergeSide {
                        side: MergeSide::Top,
                    })
                    .expect("mutate on top");
            }
            WaitingFor::ChooseOneOfBranch { branches, .. } => {
                offered_branches = branches.len();
                runner
                    .act(GameAction::ChooseBranch { index: branch })
                    .expect("choose the zone");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert_eq!(
        offered_branches, 2,
        "the battlefield-or-hand choice is offered"
    );
    assert_eq!(
        runner.state().objects[&land].zone,
        Zone::Exile,
        "reach guard: the land was exiled first"
    );
    (runner, found, land)
}

/// CR 608.2d: choosing the battlefield puts the found card onto it.
#[test]
fn illuna_puts_the_found_card_onto_the_battlefield_when_chosen() {
    let (runner, found, _) = illuna_mutates(0);
    assert_eq!(runner.state().objects[&found].zone, Zone::Battlefield);
}

/// CR 608.2d: choosing the hand puts the found card into P0's hand instead.
#[test]
fn illuna_puts_the_found_card_into_hand_when_chosen() {
    let (runner, found, _) = illuna_mutates(1);
    assert_eq!(runner.state().objects[&found].zone, Zone::Hand);
}

// ---------------------------------------------------------------------------
// Scholar of New Horizons
// ---------------------------------------------------------------------------

const SCHOLAR_OF_NEW_HORIZONS: &str = "This creature enters with a +1/+1 counter on it.\n{T}, Remove a counter from a permanent you control: Search your library for a Plains card and reveal it. If an opponent controls more lands than you, you may put that card onto the battlefield tapped. If you don't put the card onto the battlefield, put it into your hand. Then shuffle.";

/// Three players. P0 controls Scholar of New Horizons (with its +1/+1 counter)
/// and two lands; P1 controls `p1_lands` lands and P2 one. P0 activates the
/// Scholar, accepting the "you may" when `accept`. Returns the runner and the
/// Plains card of P0's library.
fn scholar_search(p1_lands: usize, accept: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let scholar = scenario
        .add_creature_from_oracle(P0, "Scholar of New Horizons", 1, 1, SCHOLAR_OF_NEW_HORIZONS)
        .id();
    scenario.with_counter(scholar, CounterType::Plus1Plus1, 1);
    for i in 0..2 {
        scenario.add_land(P0, &format!("Own Land {i}"));
    }
    for i in 0..p1_lands {
        scenario.add_land(P1, &format!("Rival Land {i}"));
    }
    scenario.add_land(P2, "Far Land");
    let plains = scenario
        .add_land_to_library_top(P0, "Plains")
        .with_subtypes(vec!["Plains"])
        .id();
    scenario.add_card_to_library_top(P0, "Library Card");
    let mut runner = scenario.build();
    let activation = runner
        .activate(scholar, 0)
        .pay_with(&[scholar])
        .search_first_legal();
    let activation = if accept {
        activation.accept_optional()
    } else {
        activation.decline_optional()
    };
    activation.resolve();
    assert!(
        runner.state().stack.is_empty(),
        "{:?}",
        runner.state().waiting_for
    );
    assert!(
        runner.state().objects[&scholar].tapped,
        "reach guard: the Scholar was activated"
    );
    (runner, plains)
}

/// CR 608.2c + CR 608.2d: an opponent controls more lands (3 > 2), and P0
/// puts the Plains onto the battlefield tapped.
#[test]
fn scholar_puts_the_plains_onto_the_battlefield_when_an_opponent_has_more_lands() {
    let (runner, plains) = scholar_search(3, true);
    let card = &runner.state().objects[&plains];
    assert_eq!(card.zone, Zone::Battlefield);
    assert!(card.tapped, "the Plains enters tapped");
}

/// Control: no opponent controls more lands (1 and 1 against 2), so the Plains
/// goes to P0's hand even though P0 would accept.
#[test]
fn scholar_puts_the_plains_into_hand_when_no_opponent_has_more_lands() {
    let (runner, plains) = scholar_search(1, true);
    assert_eq!(runner.state().objects[&plains].zone, Zone::Hand);
}

/// CR 608.2d: declining the "you may" also sends the Plains to P0's hand.
#[test]
fn scholar_puts_the_plains_into_hand_when_p0_declines() {
    let (runner, plains) = scholar_search(3, false);
    assert_eq!(runner.state().objects[&plains].zone, Zone::Hand);
}

// ---------------------------------------------------------------------------
// Rashmi, Eternities Crafter
// ---------------------------------------------------------------------------

const RASHMI: &str = "Whenever you cast your first spell each turn, reveal the top card of your library. You may cast it without paying its mana cost if it's a spell with lesser mana value. If you don't cast it, put it into your hand.";

fn green(count: usize) -> Vec<ManaUnit> {
    (0..count)
        .map(|_| ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]))
        .collect()
}

/// Three players. P0 controls Rashmi and casts a three-mana creature spell, its
/// first spell this turn; the top card of P0's library is a creature card of
/// mana value `top_mana_value`. Every "you may" is accepted. Returns the runner
/// and the top card.
fn rashmi_reveal(top_mana_value: u32) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Rashmi, Eternities Crafter", 2, 3, RASHMI);
    let top = scenario
        .add_creature_to_library_top(P0, "Top Beast", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            generic: top_mana_value - 1,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    let first = scenario
        .add_creature_to_hand(P0, "First Spell Beast", 3, 3)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    scenario.with_mana_pool(P0, green(3));
    let mut runner = scenario.build();
    runner.cast(first).commit();
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert!(
        runner.state().stack.is_empty(),
        "{:?}",
        runner.state().waiting_for
    );
    assert_eq!(
        runner.state().objects[&first].zone,
        Zone::Battlefield,
        "reach guard: the first spell resolved"
    );
    (runner, top)
}

/// CR 601.2e + CR 202.3: a two-mana card under a three-mana first spell is
/// cast for free and resolves.
#[test]
fn rashmi_casts_a_revealed_spell_with_lesser_mana_value() {
    let (runner, top) = rashmi_reveal(2);
    assert_eq!(runner.state().objects[&top].zone, Zone::Battlefield);
}

/// Control: a four-mana card is not lesser, so it cannot be cast this way and
/// goes to P0's hand.
#[test]
fn rashmi_puts_a_revealed_card_with_greater_mana_value_into_hand() {
    let (runner, top) = rashmi_reveal(4);
    assert_eq!(runner.state().objects[&top].zone, Zone::Hand);
}

/// Control: equal mana value (three) is not lesser either.
#[test]
fn rashmi_puts_a_revealed_card_with_equal_mana_value_into_hand() {
    let (runner, top) = rashmi_reveal(3);
    assert_eq!(runner.state().objects[&top].zone, Zone::Hand);
}

// ---------------------------------------------------------------------------
// "Whenever ~ attacks an opponent" (Kaalia of the Vast's trigger)
// ---------------------------------------------------------------------------

const KAALIA: &str = "Flying\nWhenever Kaalia attacks an opponent, you may put an Angel, Demon, or Dragon creature card from your hand onto the battlefield tapped and attacking that opponent.";

/// Three players. P0 attacks with Kaalia of the Vast at `target`, holding a
/// Dragon creature card; every "you may" is accepted, the Dragon is picked and
/// it is sent at P1 when its destination is asked. Returns the runner and the
/// Dragon card.
fn kaalia_attack(target: impl FnOnce(&mut GameScenario) -> AttackTarget) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let kaalia = scenario
        .add_creature_from_oracle(P0, "Kaalia of the Vast", 2, 2, KAALIA)
        .id();
    let dragon = scenario
        .add_creature_to_hand(P0, "Hand Dragon", 5, 5)
        .with_subtypes(vec!["Dragon"])
        .id();
    let attack_target = target(&mut scenario);
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .declare_attackers(&[(kaalia, attack_target)])
        .expect("Kaalia attacks");
    for _ in 0..64 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept");
            }
            WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(dragon)),
                    })
                    .expect("pick the Dragon");
            }
            WaitingFor::EffectZoneChoice { cards, .. } => {
                let chosen = if cards.contains(&dragon) {
                    vec![dragon]
                } else {
                    Vec::new()
                };
                runner
                    .act(GameAction::SelectCards { cards: chosen })
                    .expect("pick the Dragon");
            }
            WaitingFor::EntryAttackTargetChoice { .. } => {
                runner
                    .act(GameAction::ChooseEntryAttackTarget {
                        target: AttackTarget::Player(P1),
                    })
                    .expect("the Dragon attacks P1");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert!(
        runner.state().stack.is_empty(),
        "{:?}",
        runner.state().waiting_for
    );
    (runner, dragon)
}

/// CR 102.3 + CR 508.4: attacking the opponent P1 triggers; the Dragon enters
/// tapped and attacking.
#[test]
fn kaalia_attacking_an_opponent_puts_the_dragon_in_attacking() {
    let (runner, dragon) = kaalia_attack(|_| AttackTarget::Player(P1));
    let card = &runner.state().objects[&dragon];
    assert_eq!(card.zone, Zone::Battlefield);
    assert!(card.tapped, "the Dragon enters tapped");
    let combat = runner.state().combat.as_ref().expect("combat");
    let entry = combat
        .attackers
        .iter()
        .find(|attacker| attacker.object_id == dragon)
        .unwrap_or_else(|| panic!("the Dragon is attacking: {:?}", runner.state().waiting_for));
    assert_eq!(entry.attack_target, AttackTarget::Player(P1));
}

/// Control (CR 508.1b): attacking P1's planeswalker is not attacking an
/// opponent, so the ability does not trigger and the Dragon stays in hand.
#[test]
fn kaalia_attacking_a_planeswalker_does_not_trigger() {
    let (runner, dragon) = kaalia_attack(|scenario| {
        let walker = scenario
            .add_planeswalker_from_oracle(P1, "Rival Walker", "Walker", 5, "")
            .id();
        AttackTarget::Planeswalker(walker)
    });
    assert_eq!(runner.state().objects[&dragon].zone, Zone::Hand);
}

// ---------------------------------------------------------------------------
// Struggle for Project Purity (Enclave)
// ---------------------------------------------------------------------------

const STRUGGLE: &str = "As this enchantment enters, choose Brotherhood or Enclave.\n• Brotherhood — At the beginning of your upkeep, each opponent draws a card. You draw a card for each card drawn this way.\n• Enclave — Whenever a player attacks you with one or more creatures, that player gets twice that many rad counters.";

/// Three players. P0 controls Struggle for Project Purity with Enclave chosen;
/// on P1's turn, two of P1's creatures attack `defender`. Returns the rad
/// counters P1 has once the stack is empty.
fn enclave_rad_after_attack(defender: PlayerId) -> u32 {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let struggle = scenario
        .add_enchantment_from_oracle(P0, "Struggle for Project Purity", STRUGGLE)
        .id();
    let first = scenario.add_creature(P1, "Raider One", 2, 2).id();
    let second = scenario.add_creature(P1, "Raider Two", 2, 2).id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&struggle)
        .unwrap()
        .chosen_attributes
        .push(ChosenAttribute::Label("Enclave".to_string()));
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (first, AttackTarget::Player(defender)),
            (second, AttackTarget::Player(defender)),
        ])
        .expect("P1 attacks");
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert!(
        runner.state().stack.is_empty(),
        "{:?}",
        runner.state().waiting_for
    );
    runner.state().players[1].player_counter(&PlayerCounterKind::Rad)
}

/// CR 122.1 + CR 508.1: two creatures attack P0, so P1 gets twice two rad
/// counters.
#[test]
fn enclave_gives_twice_as_many_rad_counters_as_attackers() {
    assert_eq!(enclave_rad_after_attack(P0), 4);
}

/// Control: attacking another player does not trigger P0's Enclave.
#[test]
fn enclave_ignores_attacks_on_another_player() {
    assert_eq!(enclave_rad_after_attack(P2), 0);
}

// ---------------------------------------------------------------------------
// Field-Tested Frying Pan
// ---------------------------------------------------------------------------

const FRYING_PAN: &str = "When this Equipment enters, create a Food token, then create a 1/1 white Halfling creature token and attach this Equipment to it.\nEquipped creature has \"Whenever you gain life, this creature gets +X/+X until end of turn, where X is the amount of life you gained.\"\nEquip {2}";

/// Three players. P0's 2/2 carries Field-Tested Frying Pan beside a bare 2/2;
/// P0 casts "You gain 2 life." then "You gain 3 life.". Returns the two
/// creatures' power afterwards.
fn frying_pan_powers() -> (i32, i32) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let pan = scenario
        .add_artifact_from_oracle(P0, "Field-Tested Frying Pan", FRYING_PAN)
        .with_subtypes(vec!["Equipment"])
        .id();
    let equipped = scenario.add_creature(P0, "Pan Bearer", 2, 2).id();
    let bare = scenario.add_creature(P0, "Bare Bear", 2, 2).id();
    scenario.add_creature(P2, "Far Bear", 2, 2);
    let small = scenario
        .add_spell_to_hand_from_oracle(P0, "Small Gain", false, "You gain 2 life.")
        .id();
    let big = scenario
        .add_spell_to_hand_from_oracle(P0, "Big Gain", false, "You gain 3 life.")
        .id();
    let mut runner = scenario.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), pan, equipped);
    engine::game::layers::flush_layers(runner.state_mut());
    for spell in [small, big] {
        runner.cast(spell).resolve();
        for _ in 0..8 {
            if runner.state().stack.is_empty() {
                break;
            }
            runner
                .act(GameAction::PassPriority)
                .expect("resolve trigger");
        }
    }
    engine::game::layers::flush_layers(runner.state_mut());
    let power = |id: ObjectId| runner.state().objects[&id].power.unwrap_or_default();
    (power(equipped), power(bare))
}

/// CR 603.2 + CR 119.3: each life gain pumps the equipped creature by the life
/// gained in THAT event (2, then 3), not by the turn's running total (2, then 5).
/// Control: the unequipped creature is not pumped.
#[test]
fn frying_pan_pumps_by_the_life_gained_in_each_event() {
    assert_eq!(frying_pan_powers(), (2 + 2 + 3, 2));
}

// ---------------------------------------------------------------------------
// Waste Management
// ---------------------------------------------------------------------------

const WASTE_MANAGEMENT: &str = "Kicker {3}{B} (You may pay an additional {3}{B} as you cast this spell.)\nExile up to two target cards from a single graveyard. If this spell was kicked, instead exile target player's graveyard. Create a 2/2 black Rogue creature token for each creature card exiled this way.";

struct WasteBoard {
    runner: GameRunner,
    /// P1's graveyard: a creature card and a land card.
    p1_cards: Vec<ObjectId>,
    /// P2's graveyard: two creature cards.
    p2_cards: Vec<ObjectId>,
}

/// Three players. P0 casts Waste Management, kicked or not, choosing the two
/// cards in P1's graveyard as the "up to two target cards" and P2 as the
/// "target player" when that target is asked for.
fn waste_management(kicked: bool) -> WasteBoard {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_mana_pool(
        P0,
        (0..7)
            .map(|_| ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]))
            .collect(),
    );
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Waste Management", true, WASTE_MANAGEMENT)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Black],
        })
        .id();
    let p1_cards = vec![
        scenario
            .add_creature_to_graveyard(P1, "P1 Dead Bear", 2, 2)
            .id(),
        scenario.add_land_to_graveyard(P1, "P1 Dead Land").id(),
    ];
    let p2_cards = vec![
        scenario
            .add_creature_to_graveyard(P2, "P2 Dead Bear", 2, 2)
            .id(),
        scenario
            .add_creature_to_graveyard(P2, "P2 Dead Elk", 3, 3)
            .id(),
    ];
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Waste Management");
    let mut object_targets = p1_cards.clone().into_iter();
    for _ in 0..24 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost {
                index: if kicked { 0 } else { 1 },
            },
            WaitingFor::TargetSelection { selection, .. } => {
                let legal = &selection.current_legal_targets;
                let target = if legal.contains(&TargetRef::Player(P2)) {
                    Some(TargetRef::Player(P2))
                } else {
                    object_targets
                        .next()
                        .map(TargetRef::Object)
                        .filter(|t| legal.contains(t))
                };
                GameAction::ChooseTarget { target }
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            _ => break,
        };
        runner.act(action).expect("answer Waste Management prompt");
    }
    assert!(
        runner.state().stack.is_empty(),
        "{:?}",
        runner.state().waiting_for
    );
    WasteBoard {
        runner,
        p1_cards,
        p2_cards,
    }
}

fn rogue_tokens(runner: &GameRunner) -> usize {
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.controller == P0 && o.name == "Rogue")
        .count()
}

/// CR 608.2c: unkicked, the two targeted cards are exiled and one Rogue is
/// created for the creature card among them; P2's graveyard is untouched.
#[test]
fn waste_management_unkicked_exiles_the_targets_and_makes_rogues() {
    let board = waste_management(false);
    let zone = |id: &ObjectId| board.runner.state().objects[id].zone;
    assert!(board.p1_cards.iter().all(|id| zone(id) == Zone::Exile));
    assert!(board.p2_cards.iter().all(|id| zone(id) == Zone::Graveyard));
    assert_eq!(rogue_tokens(&board.runner), 1);
}

/// CR 608.2c + CR 702.33d: kicked, the target player's graveyard is exiled
/// INSTEAD of the two target cards; one Rogue per creature card exiled (two).
#[test]
fn waste_management_kicked_exiles_only_the_target_players_graveyard() {
    let board = waste_management(true);
    let zone = |id: &ObjectId| board.runner.state().objects[id].zone;
    assert!(board.p2_cards.iter().all(|id| zone(id) == Zone::Exile));
    assert!(board.p1_cards.iter().all(|id| zone(id) == Zone::Graveyard));
    assert_eq!(rogue_tokens(&board.runner), 2);
}

// ---------------------------------------------------------------------------
// Noble Quarry
// ---------------------------------------------------------------------------

const NOBLE_QUARRY: &str = "Bestow {5}{G} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nAll creatures able to block this creature or enchanted creature do so.\nEnchanted creature gets +1/+1.";

/// Three players. P0 attacks P1 with `attacker_is_quarry` deciding whether
/// Noble Quarry or a vanilla creature attacks; P1 has two untapped creatures.
/// Returns the runner at P1's block declaration, the attacker and P1's creatures.
fn noble_quarry_attack(attacker_is_quarry: bool) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let quarry = scenario
        .add_creature_from_oracle(P0, "Noble Quarry", 1, 1, NOBLE_QUARRY)
        .id();
    let vanilla = scenario.add_creature(P0, "Plain Bear", 2, 2).id();
    let blockers = vec![
        scenario.add_creature(P1, "Wall One", 0, 4).id(),
        scenario.add_creature(P1, "Wall Two", 0, 4).id(),
    ];
    scenario.add_creature(P2, "Far Bear", 2, 2);
    let mut runner = scenario.build();
    for _ in 0..32 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareAttackers { .. } => break,
            _ => runner
                .act(GameAction::PassPriority)
                .expect("pass to attacks"),
        };
    }
    let attacker = if attacker_is_quarry { quarry } else { vanilla };
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(attacker, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("declare attackers");
    for _ in 0..32 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => runner
                .act(GameAction::PassPriority)
                .expect("pass to blocks"),
        };
    }
    (runner, attacker, blockers)
}

/// CR 509.1c: every creature able to block the attacking Noble Quarry must do
/// so; a declaration that leaves one out breaks the requirement.
#[test]
fn noble_quarry_compels_every_able_blocker() {
    use engine::game::combat::validate_blockers_for_player;
    let (runner, quarry, blockers) = noble_quarry_attack(true);
    let all: Vec<_> = blockers.iter().map(|&b| (b, quarry)).collect();
    validate_blockers_for_player(runner.state(), P1, &all)
        .expect("both creatures blocking Noble Quarry obey the requirement");
    assert!(validate_blockers_for_player(runner.state(), P1, &[]).is_err());
    assert!(validate_blockers_for_player(runner.state(), P1, &all[..1]).is_err());
}

/// Control: an ordinary attacker imposes no requirement, so not blocking is legal.
#[test]
fn noble_quarry_does_not_lure_for_another_attacker() {
    use engine::game::combat::validate_blockers_for_player;
    let (runner, _, _) = noble_quarry_attack(false);
    validate_blockers_for_player(runner.state(), P1, &[])
        .expect("no requirement without Noble Quarry attacking");
}

// ---------------------------------------------------------------------------
// Holy Avenger
// ---------------------------------------------------------------------------

const HOLY_AVENGER: &str = "Equipped creature has double strike.\nWhenever equipped creature deals combat damage, you may put an Aura card from your hand onto the battlefield attached to it.\nEquip {2}{W}";

/// Three players. P0's equipped creature attacks P1 unblocked; the combat
/// damage trigger puts the Aura from P0's hand onto the battlefield. Returns
/// the Aura's zone and the object it is attached to, plus the equipped creature.
fn holy_avenger_aura_host() -> (Zone, Option<AttachTarget>, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::PreCombatMain);
    let avenger = scenario
        .add_artifact_from_oracle(P0, "Holy Avenger", HOLY_AVENGER)
        .with_subtypes(vec!["Equipment"])
        .id();
    let equipped = scenario.add_creature(P0, "Avenger Bearer", 2, 2).id();
    scenario.add_creature(P0, "Idle Bear", 2, 2);
    scenario.add_creature(P2, "Far Bear", 2, 2);
    let aura = scenario
        .add_enchantment_to_hand_from_oracle(
            P0,
            "Plain Blessing",
            "Enchant creature\nEnchanted creature gets +1/+1.",
        )
        .with_subtypes(vec!["Aura"])
        .id();
    let mut runner = scenario.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), avenger, equipped);
    engine::game::layers::flush_layers(runner.state_mut());
    for _ in 0..32 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareAttackers { .. } => break,
            _ => runner
                .act(GameAction::PassPriority)
                .expect("pass to attacks"),
        };
    }
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(equipped, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("declare attackers");
    for _ in 0..64 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::EffectZoneChoice { cards, .. } if cards.contains(&aura) => {
                GameAction::SelectCards { cards: vec![aura] }
            }
            WaitingFor::Priority { .. }
                if runner.state().objects[&aura].zone == Zone::Hand
                    || !runner.state().stack.is_empty() =>
            {
                GameAction::PassPriority
            }
            _ => break,
        };
        if runner.act(action).is_err() {
            break;
        }
    }
    let aura_obj = &runner.state().objects[&aura];
    (aura_obj.zone, aura_obj.attached_to, equipped)
}

/// CR 303.4f + CR 608.2k: the Aura enters attached to the equipped creature that
/// dealt the combat damage ("attached to it"), not unattached.
#[test]
fn holy_avenger_puts_the_aura_onto_the_equipped_creature() {
    let (zone, host, equipped) = holy_avenger_aura_host();
    assert_eq!(zone, Zone::Battlefield);
    assert_eq!(host, Some(AttachTarget::Object(equipped)));
}
