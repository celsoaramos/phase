//! Cobertura (MEC, bloco mec17): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Cast `spell` (P0, free) choosing exactly `targets`, then answer every prompt
/// with its first legal answer until the stack is empty.
fn cast_with_targets(runner: &mut GameRunner, spell: ObjectId, targets: &[ObjectId]) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: targets.iter().copied().map(TargetRef::Object).collect(),
            },
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
}

const BLOW_YOUR_HOUSE_DOWN: &str =
    "Up to three target creatures can't block this turn. Destroy any of them that are Walls.";

/// Where Blow Your House Down left P1's targeted Wall, targeted bear and
/// untargeted Wall.
#[derive(Debug, PartialEq, Eq)]
struct HouseOutcome {
    targeted_wall: Zone,
    bear: Zone,
    other_wall: Zone,
    bear_can_block: bool,
    other_wall_can_block: bool,
}

/// P0 casts Blow Your House Down at the creatures `pick` names.
fn blow_your_house_down(pick: fn(ObjectId, ObjectId) -> Vec<ObjectId>) -> HouseOutcome {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let wall = sc
        .add_creature(P1, "Stone Wall", 0, 8)
        .with_subtypes(vec!["Wall"])
        .id();
    let bear = sc.add_creature(P1, "Bear", 2, 2).id();
    let other_wall = sc
        .add_creature(P1, "Brick Wall", 0, 6)
        .with_subtypes(vec!["Wall"])
        .id();
    let raider = sc.add_creature(P0, "Raider", 2, 2).id();
    let spell = sc
        .add_spell_to_hand(P0, "Blow Your House Down", false)
        .from_oracle_text(BLOW_YOUR_HOUSE_DOWN)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    cast_with_targets(&mut runner, spell, &pick(wall, bear));
    let state = runner.state();
    HouseOutcome {
        targeted_wall: state.objects[&wall].zone,
        bear: state.objects[&bear].zone,
        other_wall: state.objects[&other_wall].zone,
        bear_can_block: engine::game::combat::can_block_pair(state, bear, raider),
        other_wall_can_block: engine::game::combat::can_block_pair(state, other_wall, raider),
    }
}

/// CR 608.2c + CR 701.8a: "Up to three target creatures can't block this
/// turn. Destroy any of them that are Walls." Only the targeted Wall is
/// destroyed; the targeted non-Wall stays but can't block, and the untargeted
/// Wall stays able to block.
#[test]
fn blow_your_house_down_plays() {
    assert_eq!(
        blow_your_house_down(|wall, bear| vec![wall, bear]),
        HouseOutcome {
            targeted_wall: Zone::Graveyard,
            bear: Zone::Battlefield,
            other_wall: Zone::Battlefield,
            bear_can_block: false,
            other_wall_can_block: true,
        }
    );
    // Control: with only the bear targeted, no Wall is destroyed.
    assert_eq!(
        blow_your_house_down(|_, bear| vec![bear]),
        HouseOutcome {
            targeted_wall: Zone::Battlefield,
            bear: Zone::Battlefield,
            other_wall: Zone::Battlefield,
            bear_can_block: false,
            other_wall_can_block: true,
        }
    );
}

const FAVORABLE_DESTINY: &str = "Enchant creature\nEnchanted creature gets +1/+2 as long as it's white.\nEnchanted creature has shroud as long as its controller controls another creature.";

/// P0's white 2/2 Knight wears Favorable Destiny; P0 also controls
/// `p0_others` more creatures and P1 controls two creatures. Returns the
/// Knight's power, toughness and whether it has shroud.
fn favorable_destiny(p0_others: usize) -> (i32, i32, bool) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let knight = sc
        .add_creature(P0, "Knight", 2, 2)
        .with_color(vec![ManaColor::White])
        .id();
    for i in 0..p0_others {
        sc.add_creature(P0, &format!("Squire {i}"), 1, 1);
    }
    sc.add_creature(P1, "Rival A", 2, 2);
    sc.add_creature(P1, "Rival B", 2, 2);
    let aura = sc
        .add_enchantment_from_oracle(P0, "Favorable Destiny", FAVORABLE_DESTINY)
        .with_subtypes(vec!["Aura"])
        .id();
    let mut runner = sc.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), aura, knight);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let state = runner.state();
    let obj = &state.objects[&knight];
    (
        obj.power.unwrap_or_default(),
        obj.toughness.unwrap_or_default(),
        obj.has_keyword(&Keyword::Shroud),
    )
}

/// CR 611.3a + CR 109.4 + CR 702.18a: "Enchanted creature gets +1/+2 as long
/// as it's white. Enchanted creature has shroud as long as its controller
/// controls another creature." With another creature under P0, the white
/// Knight is 3/4 with shroud.
#[test]
fn favorable_destiny_plays() {
    assert_eq!(favorable_destiny(1), (3, 4, true));
    // Control: alone under P0 (P1's creatures don't count), no shroud.
    assert_eq!(favorable_destiny(0), (3, 4, false));
}

// ── Emblemas com substituição ou habilidade ativada ─────────────────────────
// CR 114.1 + CR 114.4: an emblem's abilities — replacement effects and
// activated abilities included — function from the command zone.

/// Resolve the stack, answering target prompts with `targets` and every other
/// prompt with its first legal answer, until P0 holds priority on an empty
/// stack (or the game ends).
fn settle(runner: &mut GameRunner, targets: &[TargetRef]) {
    for _ in 0..60 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::GameOver { .. } => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: targets.to_vec(),
            },
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
}

/// P0 activates loyalty ability `index` of `walker` and lets it resolve.
fn activate(runner: &mut GameRunner, walker: ObjectId, index: usize) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: walker,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("the loyalty ability is activated");
    settle(runner, &[]);
}

/// P0's emblem in the command zone.
fn p0_emblem(runner: &GameRunner) -> ObjectId {
    let state = runner.state();
    state
        .command_zone
        .iter()
        .copied()
        .find(|id| state.objects[id].is_emblem && state.objects[id].owner == P0)
        .expect("P0 has an emblem")
}

/// P0 casts a free "~ deals `amount` damage to target player." at itself.
fn p0_burns_itself(sc: &mut GameScenario, amount: u32) -> ObjectId {
    sc.add_spell_to_hand(P0, "Self Burn", false)
        .from_oracle_text(&format!("~ deals {amount} damage to target player."))
        .with_mana_cost(free())
        .id()
}

fn cast_at(runner: &mut GameRunner, spell: ObjectId, targets: &[TargetRef]) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    settle(runner, targets);
}

const AJANI_STEADFAST: &str = "[+1]: Until end of turn, up to one target creature gets +1/+1 and gains first strike, vigilance, and lifelink.\n[−2]: Put a +1/+1 counter on each creature you control and a loyalty counter on each other planeswalker you control.\n[−7]: You get an emblem with \"If a source would deal damage to you or a planeswalker you control, prevent all but 1 of that damage.\"";

/// P0 (with Ajani at 7) uses the −7 when `ultimate`, then burns itself for 5.
/// Returns P0's life.
fn ajani_steadfast(ultimate: bool) -> i32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let ajani = sc
        .add_planeswalker_from_oracle(P0, "Ajani Steadfast", "Ajani", 7, AJANI_STEADFAST)
        .id();
    let burn = p0_burns_itself(&mut sc, 5);
    let mut runner = sc.build();
    if ultimate {
        activate(&mut runner, ajani, 2);
    }
    cast_at(&mut runner, burn, &[TargetRef::Player(P0)]);
    runner.state().players[P0.0 as usize].life
}

/// CR 615.1 + CR 114.4: Ajani Steadfast's −7 emblem prevents all but 1 of the
/// damage a source would deal to P0; without the emblem all 5 is dealt.
#[test]
fn ajani_steadfast_emblem_prevents_all_but_one() {
    assert_eq!(ajani_steadfast(true), 19);
    // Control: no emblem, the full 5 damage.
    assert_eq!(ajani_steadfast(false), 15);
}

const SERRA_THE_BENEVOLENT: &str = "[+2]: Creatures you control with flying get +1/+1 until end of turn.\n[−3]: Create a 4/4 white Angel creature token with flying and vigilance.\n[−6]: You get an emblem with \"If you control a creature, damage that would reduce your life total to less than 1 reduces it to 1 instead.\"";

/// P0 at 3 life (with Serra at 6 and, when `creature`, a creature) uses the −6
/// and burns itself for 5. Returns P0's life.
fn serra_the_benevolent(creature: bool) -> i32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let serra = sc
        .add_planeswalker_from_oracle(P0, "Serra the Benevolent", "Serra", 6, SERRA_THE_BENEVOLENT)
        .id();
    if creature {
        sc.add_creature(P0, "Squire", 1, 1);
    }
    let burn = p0_burns_itself(&mut sc, 5);
    let mut runner = sc.build();
    runner.state_mut().players[P0.0 as usize].life = 3;
    activate(&mut runner, serra, 2);
    cast_at(&mut runner, burn, &[TargetRef::Player(P0)]);
    runner.state().players[P0.0 as usize].life
}

/// CR 614.1 + CR 114.4: Serra the Benevolent's −6 emblem: while P0 controls a
/// creature, damage that would take P0 below 1 leaves it at 1.
#[test]
fn serra_the_benevolent_emblem_floors_life_at_one() {
    assert_eq!(serra_the_benevolent(true), 1);
    // Control: with no creature the emblem does nothing; 3 - 5 = -2.
    assert_eq!(serra_the_benevolent(false), -2);
}

const KARN_LIVING_LEGACY: &str = "[+1]: Create a tapped Powerstone token. (It's an artifact with \"{T}: Add {C}. This mana can't be spent to cast a nonartifact spell.\")\n[−1]: Pay any amount of mana. Look at that many cards from the top of your library, then put one of those cards into your hand and the rest on the bottom of your library in a random order.\n[−7]: You get an emblem with \"Tap an untapped artifact you control: This emblem deals 1 damage to any target.\"";

/// P0 (Karn at 7, an untapped artifact) uses the −7, then activates the emblem
/// at P1's 1/1. Returns where the 1/1 ended and whether the artifact is tapped.
fn karn_living_legacy() -> (Zone, bool) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let karn = sc
        .add_planeswalker_from_oracle(P0, "Karn, Living Legacy", "Karn", 7, KARN_LIVING_LEGACY)
        .id();
    let relic = sc.add_artifact_from_oracle(P0, "Relic", "").id();
    let goblin = sc.add_creature(P1, "Goblin", 1, 1).id();
    let mut runner = sc.build();
    activate(&mut runner, karn, 2);
    let emblem = p0_emblem(&runner);
    runner
        .act(GameAction::ActivateAbility {
            source_id: emblem,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("the emblem's ability is activated");
    settle(&mut runner, &[TargetRef::Object(goblin)]);
    let state = runner.state();
    (state.objects[&goblin].zone, state.objects[&relic].tapped)
}

/// CR 113.3b + CR 114.4: Karn, Living Legacy's −7 emblem is an activated
/// ability: tapping an untapped artifact deals 1 damage to any target.
#[test]
fn karn_living_legacy_emblem_taps_an_artifact_to_ping() {
    assert_eq!(karn_living_legacy(), (Zone::Graveyard, true));
}

/// Control: with no untapped artifact the emblem's cost can't be paid.
#[test]
fn karn_living_legacy_emblem_needs_an_untapped_artifact() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let karn = sc
        .add_planeswalker_from_oracle(P0, "Karn, Living Legacy", "Karn", 7, KARN_LIVING_LEGACY)
        .id();
    let goblin = sc.add_creature(P1, "Goblin", 1, 1).id();
    let mut runner = sc.build();
    activate(&mut runner, karn, 2);
    let emblem = p0_emblem(&runner);
    let activated = runner.act(GameAction::ActivateAbility {
        source_id: emblem,
        ability_index: 0,
        payment_mode: Default::default(),
    });
    assert!(activated.is_err(), "no artifact to tap: {activated:?}");
    assert_eq!(runner.state().objects[&goblin].zone, Zone::Battlefield);
}

const OB_NIXILIS_OF_THE_BLACK_OATH: &str = "[+2]: Each opponent loses 1 life. You gain life equal to the life lost this way.\n[−2]: Create a 5/5 black Demon creature token with flying. You lose 2 life.\n[−8]: You get an emblem with \"{1}{B}, Sacrifice a creature: You gain X life and draw X cards, where X is the sacrificed creature's power.\"";

/// P0 (Ob Nixilis at 8, two Swamps, a creature of power `power`) uses the −8,
/// then activates the emblem sacrificing that creature. Returns P0's life and
/// hand-size gain.
fn ob_nixilis_of_the_black_oath(power: i32) -> (i32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1", "Card 2", "Card 3", "Card 4", "Card 5"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let ob = sc
        .add_planeswalker_from_oracle(
            P0,
            "Ob Nixilis of the Black Oath",
            "Nixilis",
            8,
            OB_NIXILIS_OF_THE_BLACK_OATH,
        )
        .id();
    sc.add_basic_land(P0, ManaColor::Black);
    sc.add_basic_land(P0, ManaColor::Black);
    let fodder = sc.add_creature(P0, "Fodder", power, power).id();
    let mut runner = sc.build();
    activate(&mut runner, ob, 2);
    let emblem = p0_emblem(&runner);
    let hand_before = runner.state().players[P0.0 as usize].hand.len();
    runner
        .act(GameAction::ActivateAbility {
            source_id: emblem,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("the emblem's ability is activated");
    settle(&mut runner, &[]);
    let state = runner.state();
    assert_eq!(state.objects[&fodder].zone, Zone::Graveyard);
    (
        state.players[P0.0 as usize].life,
        state.players[P0.0 as usize].hand.len() - hand_before,
    )
}

/// CR 113.3b + CR 114.4: Ob Nixilis of the Black Oath's −8 emblem: {1}{B} and
/// a sacrificed creature give X life and X cards, X its power.
#[test]
fn ob_nixilis_of_the_black_oath_emblem_sacrifices_for_life_and_cards() {
    assert_eq!(ob_nixilis_of_the_black_oath(3), (23, 3));
    // Control: a power-1 creature gives 1 life and 1 card.
    assert_eq!(ob_nixilis_of_the_black_oath(1), (21, 1));
}
