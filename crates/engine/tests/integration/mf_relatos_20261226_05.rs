//! Relatos da mesa, rodada de 26/12/2026 05h UTC: Likeness Looter, Shadow of the Grave,
//! Thunderous Debut, Rain of Riches e Ballad of the Black Flag.

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::ability::{ContinuousModification, Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, StackEntryKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const LIKENESS_LOOTER: &str = "Flying\n\
{T}: Draw a card, then discard a card.\n\
{X}: This creature becomes a copy of target creature card in your graveyard with mana value X, \
except it has flying and this ability. Activate only as a sorcery.";
const SHADOW_OF_THE_GRAVE: &str =
    "Return to your hand all cards in your graveyard that you cycled or discarded this turn.";
const THUNDEROUS_DEBUT: &str = "Bargain (You may sacrifice an artifact, enchantment, or token as \
you cast this spell.)\n\
Look at the top twenty cards of your library. You may reveal up to two creature cards from among \
them. If this spell was bargained, put the revealed cards onto the battlefield. Otherwise, put \
the revealed cards into your hand. Then shuffle.";
const KNIGHT_ERRANT: &str = "Look at the top six cards of your library. You may reveal up to two \
creature cards from among them. Put the revealed cards into your hand, then shuffle.";
const RAIN_OF_RICHES: &str = "The first spell you cast each turn that mana from a Treasure was \
spent to cast has cascade.";
const TREASURE: &str = "{T}, Sacrifice this artifact: Add one mana of any color.";

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// Drive to an empty stack, answering card choices with `pick` (cards the choice offers) and
/// "you may" with `accept`.
fn drive(runner: &mut GameRunner, pick: &[ObjectId], accept: bool) {
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                GameAction::PassPriority
            }
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost {
                index: usize::from(!accept),
            },
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(pick[0])),
            },
            WaitingFor::PayCost { choices, .. } => GameAction::SelectCards {
                cards: choices.into_iter().take(1).collect(),
            },
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => GameAction::SelectCards {
                cards: selectable_cards
                    .into_iter()
                    .filter(|id| pick.contains(id))
                    .collect(),
            },
            WaitingFor::DiscardChoice { cards, .. } => GameAction::SelectCards {
                cards: cards.into_iter().filter(|id| pick.contains(id)).collect(),
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("the answer is accepted");
    }
    panic!("the stack never emptied");
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id: runner.state().objects[&spell].card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is accepted");
}

fn add_mana(runner: &mut GameRunner, color: ManaType, amount: usize) {
    for _ in 0..amount {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            color,
            ObjectId(0),
            false,
            vec![],
        ));
    }
}

/// CR 707.9a: the copy keeps flying and "this ability"; the copied card's own abilities replace
/// the rest of the printed text, the looting ability included.
#[test]
fn likeness_looter_keeps_the_copy_ability_and_can_copy_again() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let looter = scenario
        .add_creature_from_oracle(P0, "Likeness Looter", 1, 1, LIKENESS_LOOTER)
        .id();
    let first = scenario
        .add_creature_to_graveyard(P0, "First Body", 4, 4)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let second = scenario
        .add_creature_to_graveyard(P0, "Second Body", 7, 7)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let mut runner = scenario.build();
    add_mana(&mut runner, ManaType::Colorless, 5);

    runner
        .activate(looter, 1)
        .x(2)
        .target_object(first)
        .resolve();
    let copy = &runner.state().objects[&looter];
    assert_eq!((copy.name.as_str(), copy.power), ("First Body", Some(4)));
    assert!(copy.has_keyword(&Keyword::Flying));
    let kept: Vec<usize> = copy
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, ability)| matches!(*ability.effect, Effect::BecomeCopy { .. }))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(kept.len(), 1, "the copy has this ability");
    assert_eq!(copy.abilities.len(), 1, "the looting ability is not kept");

    runner
        .activate(looter, kept[0])
        .x(3)
        .target_object(second)
        .resolve();
    let copy = &runner.state().objects[&looter];
    assert_eq!((copy.name.as_str(), copy.power), ("Second Body", Some(7)));
    assert!(copy.has_keyword(&Keyword::Flying));
}

/// The same tail on a triggered ability retains the trigger (Kimahri, Lazav, Hulkling).
#[test]
fn keywords_and_this_ability_on_a_trigger_retain_the_trigger() {
    let mut scenario = GameScenario::new();
    let hulkling = scenario
        .add_creature_from_oracle(
            P0,
            "Hulkling, Young Avenger",
            4,
            4,
            "Whenever you cast a noncreature spell, Hulkling becomes a copy of up to one other \
             target creature until end of turn, except his name is Hulkling, Young Avenger, \
             he's 4/4, and he has flying and this ability.",
        )
        .id();
    let runner = scenario.build();
    let triggers = &runner.state().objects[&hulkling].trigger_definitions;
    let kept = triggers.iter_all().any(|trigger| {
        trigger.definition.execute.as_ref().is_some_and(|execute| {
            matches!(&*execute.effect, Effect::BecomeCopy { additional_modifications, .. }
            if additional_modifications.iter().any(|m| matches!(
                m,
                ContinuousModification::RetainPrintedTriggerFromSource { .. }
            )) && additional_modifications.contains(&ContinuousModification::AddKeyword {
                keyword: Keyword::Flying
            }))
        })
    });
    assert!(kept, "got {triggers:?}");
}

/// CR 701.9a: only the card discarded this turn comes back.
#[test]
fn shadow_of_the_grave_returns_only_cards_discarded_this_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let looter = scenario
        .add_creature_from_oracle(
            P0,
            "Merfolk Looter",
            1,
            1,
            "{T}: Draw a card, then discard a card.",
        )
        .id();
    let old = scenario
        .add_creature_to_graveyard(P0, "Old Card", 1, 1)
        .id();
    let discarded = scenario.add_card_to_hand(P0, "Discarded Card");
    let shadow = scenario
        .add_spell_to_hand_from_oracle(P0, "Shadow of the Grave", true, SHADOW_OF_THE_GRAVE)
        .with_mana_cost(ManaCost::zero())
        .id();
    scenario.with_library_top(P0, &["Drawn Card"]);
    let mut runner = scenario.build();

    runner
        .act(GameAction::ActivateAbility {
            source_id: looter,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("looting is legal");
    drive(&mut runner, &[discarded], true);
    assert_eq!(zone(&runner, discarded), Zone::Graveyard);

    cast(&mut runner, shadow);
    drive(&mut runner, &[], true);
    assert_eq!(zone(&runner, discarded), Zone::Hand);
    assert_eq!(zone(&runner, old), Zone::Graveyard);
}

struct Debut {
    runner: GameRunner,
    creatures: [ObjectId; 3],
    land: ObjectId,
}

fn look_and_reveal(oracle: &str, bargain: bool) -> Debut {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creatures = ["Bear A", "Bear B", "Bear C"]
        .map(|name| scenario.add_creature_to_library_top(P0, name, 2, 2).id());
    let land = scenario.add_land_to_library_top(P0, "Forest").id();
    scenario.add_artifact_from_oracle(P0, "Trinket", "");
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Thunderous Debut", false, oracle)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, spell);
    drive(&mut runner, &creatures[..2], bargain);
    Debut {
        runner,
        creatures,
        land,
    }
}

/// CR 701.20e + CR 608.2c: the revealed cards go where the paid branch says; the others were only
/// looked at and stay in the library.
#[test]
fn thunderous_debut_moves_only_the_revealed_cards() {
    for (bargain, destination) in [(true, Zone::Battlefield), (false, Zone::Hand)] {
        let debut = look_and_reveal(THUNDEROUS_DEBUT, bargain);
        let [first, second, unchosen] = debut.creatures;
        assert_eq!(zone(&debut.runner, first), destination, "bargain {bargain}");
        assert_eq!(zone(&debut.runner, second), destination);
        assert_eq!(zone(&debut.runner, unchosen), Zone::Library);
        assert_eq!(zone(&debut.runner, debut.land), Zone::Library);
    }
}

/// Knight-Errant of Eos: the same instruction without a branch.
#[test]
fn unconditional_revealed_cards_go_to_hand() {
    let debut = look_and_reveal(KNIGHT_ERRANT, false);
    let [first, second, unchosen] = debut.creatures;
    assert_eq!(zone(&debut.runner, first), Zone::Hand);
    assert_eq!(zone(&debut.runner, second), Zone::Hand);
    assert_eq!(zone(&debut.runner, unchosen), Zone::Library);
    assert_eq!(zone(&debut.runner, debut.land), Zone::Library);
}

fn cascades(runner: &GameRunner) -> usize {
    let is_cascade = |entry: &&engine::types::game_state::StackEntry| {
        matches!(&entry.kind, StackEntryKind::TriggeredAbility { ability, .. }
            if matches!(ability.effect, Effect::Cascade))
    };
    runner.state().stack.iter().filter(is_cascade).count()
}

/// CR 601.2h + CR 702.85a: only the first spell each turn paid with Treasure mana cascades. A
/// spell paid with other mana neither cascades nor uses up the first one.
#[test]
fn rain_of_riches_gives_cascade_to_the_first_treasure_paid_spell_only() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Rain of Riches", RAIN_OF_RICHES);
    let treasures: Vec<ObjectId> = (0..3)
        .map(|_| {
            scenario
                .add_artifact_from_oracle(P0, "Treasure", TREASURE)
                .with_subtypes(vec!["Treasure"])
                .id()
        })
        .collect();
    let spells: Vec<ObjectId> = ["Other Mana", "First", "Second", "Third"]
        .iter()
        .map(|name| {
            scenario
                .add_creature_to_hand(P0, name, 1, 1)
                .with_mana_cost(ManaCost::Cost {
                    shards: vec![ManaCostShard::Red],
                    generic: 0,
                })
                .id()
        })
        .collect();
    // Only lands, so a cascade finds nothing to cast.
    for _ in 0..8 {
        scenario.add_land_to_library_top(P0, "Forest");
    }
    let mut runner = scenario.build();

    let mut seen = Vec::new();
    for (index, spell) in spells.iter().enumerate() {
        if index == 0 {
            add_mana(&mut runner, ManaType::Red, 1);
        } else {
            runner
                .act(GameAction::ActivateAbility {
                    source_id: treasures[index - 1],
                    ability_index: 0,
                    payment_mode: CastPaymentMode::Auto,
                })
                .expect("the Treasure is sacrificed");
            if matches!(
                runner.state().waiting_for,
                WaitingFor::ChooseManaColor { .. }
            ) {
                let red = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .find(|action| format!("{action:?}").contains("Red"))
                    .expect("red is offered");
                runner.act(red).expect("red mana");
            }
        }
        cast(&mut runner, *spell);
        seen.push(cascades(&runner));
        drive(&mut runner, &[], false);
    }
    assert_eq!(seen, [0, 1, 0, 0]);
}

/// The generic mana the engine asks for a {4} spell with `types` after `effect` resolved.
fn paid_after(effect: &str, legendary_artifact: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let enabler = scenario
        .add_spell_to_hand_from_oracle(P0, "Enabler", false, effect)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut spell = scenario.add_creature_to_hand(P0, "Four Drop", 4, 4);
    spell.with_mana_cost(ManaCost::generic(4));
    if legendary_artifact {
        spell.as_artifact();
    }
    let spell = spell.id();
    let mut runner = scenario.build();
    cast(&mut runner, enabler);
    drive(&mut runner, &[], false);
    add_mana(&mut runner, ManaType::Colorless, 2);
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id: runner.state().objects[&spell].card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

/// CR 601.2f + CR 611.2a: the reduction reaches only the spells the sentence names.
#[test]
fn this_turn_cost_reduction_keeps_its_spell_type() {
    let historic = "Historic spells you cast this turn cost {2} less to cast.";
    let artifact = "Artifact spells you cast this turn cost {2} less to cast.";
    let every = "Spells you cast this turn cost {2} less to cast.";
    assert!(paid_after(historic, true));
    assert!(!paid_after(historic, false), "a plain creature costs {{4}}");
    assert!(paid_after(artifact, true));
    assert!(!paid_after(artifact, false));
    assert!(paid_after(every, false));
    // Izzet Steam Maze, Goblin Maskmaker, Urza, Planeswalker.
    for types in [
        "Instant and sorcery",
        "Face-down",
        "Artifact, instant, and sorcery",
    ] {
        let effect = format!("{types} spells you cast this turn cost {{2}} less to cast.");
        assert!(!paid_after(&effect, false), "{effect}");
    }
}
