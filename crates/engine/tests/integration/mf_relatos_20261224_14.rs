//! Relatos da mesa, rodada de 24/12/2026 11h (14h UTC).

use engine::ai_support::legal_actions_full;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{
    ManaColor, ManaCost, ManaCostShard, ManaRestriction, ManaType, ManaUnit,
};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn offered(runner: &GameRunner, id: ObjectId) -> bool {
    legal_actions_full(runner.state()).2.contains_key(&id)
}

fn give_priority(runner: &mut GameRunner, player: PlayerId) {
    runner.state_mut().priority_player = player;
    runner.state_mut().waiting_for = WaitingFor::Priority { player };
}

const KOZILEK: &str = "Discard a card with mana value X: Counter target spell with mana value X.";

/// Relato a737972f. Whether Kozilek's ability is offered to P0, holding one card of
/// `held`, against a spell of mana value `on_stack` (none: empty stack).
fn kozilek_offered(held: u32, on_stack: Option<u32>) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    let kozilek = scenario
        .add_creature_from_oracle(P0, "Kozilek, the Great Distortion", 12, 12, KOZILEK)
        .id();
    scenario
        .add_spell_to_hand(P0, "Held Card", false)
        .with_mana_cost(ManaCost::generic(held));
    let spell = scenario
        .add_spell_to_hand(P1, "Their Spell", true)
        .with_mana_cost(ManaCost::generic(on_stack.unwrap_or(0)))
        .id();
    scenario.with_mana_pool(
        P1,
        vec![
            ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]);
            on_stack.unwrap_or(0) as usize
        ],
    );
    let mut runner = scenario.build();
    if on_stack.is_some() {
        give_priority(&mut runner, P1);
        drop(runner.cast(spell).commit());
        assert_eq!(runner.stack_names(), ["Their Spell"], "reach");
    }
    give_priority(&mut runner, P0);
    offered(&runner, kozilek)
}

#[test]
fn kozilek_is_offered_only_when_a_card_matches_a_spell_on_the_stack() {
    assert!(kozilek_offered(2, Some(2)));
    assert!(!kozilek_offered(3, Some(2)), "no card matches the spell");
    assert!(!kozilek_offered(2, None), "nothing to counter");
}

/// Relato c9d1cdc3: The Emperor of Palamecia's "Spend this mana only to cast a noncreature
/// spell" paid for nothing.
fn castable_with_noncreature_mana(creature: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let cost = ManaCost::Cost {
        shards: vec![ManaCostShard::Red],
        generic: 0,
    };
    let spell = if creature {
        scenario
            .add_creature_to_hand(P0, "Bear", 2, 2)
            .with_mana_cost(cost)
            .id()
    } else {
        scenario
            .add_spell_to_hand_from_oracle(P0, "Insight", true, "Draw a card.")
            .with_mana_cost(cost)
            .id()
    };
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Red,
            ObjectId(0),
            false,
            vec![ManaRestriction::OnlyForSpellType("Noncreature".to_string())],
        )],
    );
    offered(&scenario.build(), spell)
}

#[test]
fn noncreature_mana_pays_noncreature_spells_only() {
    assert!(castable_with_noncreature_mana(false));
    assert!(!castable_with_noncreature_mana(true));
}

const FLEETING_REFLECTION: &str = "Target creature you control gains hexproof until end of turn. Untap that creature. Until end of turn, it becomes a copy of up to one other target creature.";

/// Same report: the copy source is optional. Returns the target's name after resolution
/// and whether it is untapped with hexproof.
fn cast_fleeting_reflection(with_other: bool) -> (String, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let own = scenario.add_creature(P0, "Emperor", 2, 2).id();
    let other = with_other.then(|| scenario.add_creature(P1, "Slinger", 2, 4).id());
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Fleeting Reflection", true, FLEETING_REFLECTION)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&own).unwrap().tapped = true;
    assert!(offered(&runner, spell));
    let mut cast = runner.cast(spell).target_object(own);
    if let Some(other) = other {
        cast = cast.target_object(other);
    }
    cast.resolve();
    let object = &runner.state().objects[&own];
    (
        object.name.clone(),
        !object.tapped && object.has_keyword(&Keyword::Hexproof),
    )
}

#[test]
fn fleeting_reflection_copies_the_other_creature() {
    assert_eq!(
        cast_fleeting_reflection(true),
        ("Slinger".to_string(), true)
    );
}

#[test]
fn fleeting_reflection_without_another_creature_still_protects() {
    assert_eq!(
        cast_fleeting_reflection(false),
        ("Emperor".to_string(), true)
    );
}

const RAKDOS: &str = "Flying, trample\nWhen Rakdos enters, flip a coin for each creature that isn't a Demon, Devil, or Imp. Destroy each creature whose coin comes up tails.";
const BLOOD_ARTIST: &str = "Whenever Blood Artist or another creature dies, you gain 1 life.";

/// Relato 2706dfc4: Rakdos flips one coin per creature that isn't a Demon, Devil or Imp,
/// and the creatures whose coins came up tails die together.
#[test]
fn rakdos_the_showstopper_flips_for_each_creature() {
    let (mut deaths, mut survivors) = (0, 0);
    for seed in 0..12 {
        let mut scenario = GameScenario::new_n_player(2, seed);
        scenario.at_phase(Phase::PreCombatMain);
        let imp = scenario
            .add_creature(P1, "Imp", 1, 1)
            .with_subtypes(vec!["Imp"])
            .id();
        let others: Vec<_> = (0..4)
            .map(|i| {
                scenario
                    .add_creature(if i % 2 == 0 { P0 } else { P1 }, "Bear", 2, 2)
                    .with_subtypes(vec!["Bear"])
                    .id()
            })
            .collect();
        let rakdos = scenario
            .add_creature_to_hand(P0, "Rakdos, the Showstopper", 6, 6)
            .with_subtypes(vec!["Demon"])
            .from_oracle_text_with_keywords(&["Flying", "Trample"], RAKDOS)
            .with_mana_cost(ManaCost::zero())
            .id();
        let mut runner = scenario.build();
        let mut events = runner.cast(rakdos).resolve().events().to_vec();
        while !runner.state().stack.is_empty() {
            events.extend(runner.act(GameAction::PassPriority).expect("pass").events);
        }
        let flips: Vec<bool> = events
            .iter()
            .filter_map(|event| match event {
                GameEvent::CoinFlipped { won, .. } => Some(*won),
                _ => None,
            })
            .collect();
        assert_eq!(flips.len(), 4, "seed {seed}: one coin per creature");
        let dead = others
            .iter()
            .filter(|id| runner.state().objects[*id].zone == Zone::Graveyard)
            .count();
        assert_eq!(
            dead,
            flips.iter().filter(|won| !**won).count(),
            "seed {seed}"
        );
        assert_eq!(runner.state().objects[&imp].zone, Zone::Battlefield);
        assert_eq!(runner.state().objects[&rakdos].zone, Zone::Battlefield);
        deaths += dead;
        survivors += 4 - dead;
    }
    assert!(deaths > 0 && survivors > 0, "both results reached");
}

/// The destruction is one instruction (CR 608.2c): a creature that dies to it sees every
/// other creature that dies with it (CR 603.10a).
#[test]
fn rakdos_the_showstopper_destroys_all_losers_together() {
    let mut artist_died_with_others = false;
    for seed in 0..12 {
        let mut scenario = GameScenario::new_n_player(2, seed);
        scenario.at_phase(Phase::PreCombatMain);
        let artist = scenario
            .add_creature_from_oracle(P1, "Blood Artist", 0, 1, BLOOD_ARTIST)
            .id();
        for _ in 0..3 {
            scenario.add_vanilla(P0, 2, 2);
        }
        let rakdos = scenario
            .add_creature_to_hand(P0, "Rakdos, the Showstopper", 6, 6)
            .with_subtypes(vec!["Demon"])
            .from_oracle_text_with_keywords(&["Flying", "Trample"], RAKDOS)
            .with_mana_cost(ManaCost::zero())
            .id();
        let mut runner = scenario.build();
        runner.cast(rakdos).resolve();
        runner.advance_until_stack_empty();
        let players = &runner.state().players;
        let dead = players[0].graveyard.len() + players[1].graveyard.len();
        assert_eq!(
            runner.life(P1),
            20 + dead as i32,
            "seed {seed}: one trigger per death"
        );
        artist_died_with_others |=
            dead > 1 && runner.state().objects[&artist].zone == Zone::Graveyard;
    }
    assert!(artist_died_with_others, "reach");
}

/// Report 1b639305: with Mountain, Plains and Rakdos Signet, Boros Charm ({R}{W}) could
/// not be paid automatically. The Signet was chosen for {R}, and its {1} took the {W}
/// the Plains had already made.
#[test]
fn a_signet_does_not_spend_the_color_the_spell_needs() {
    for (name, signet) in [
        ("Rakdos Signet", "{1}, {T}: Add {B}{R}."),
        ("Orzhov Signet", "{1}, {T}: Add {W}{B}."),
        ("Boros Signet", "{1}, {T}: Add {R}{W}."),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_basic_land(P0, ManaColor::Red);
        scenario.add_basic_land(P0, ManaColor::White);
        scenario.add_artifact_from_oracle(P0, name, signet);
        let charm = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Boros Charm",
                true,
                "Choose one —\n• Boros Charm deals 4 damage to target player or planeswalker.\n• Permanents you control gain indestructible until end of turn.\n• Target creature gains double strike until end of turn.",
            )
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Red, ManaCostShard::White],
                generic: 0,
            })
            .id();
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&charm].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: charm,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        runner
            .act(GameAction::SelectModes { indices: vec![1] })
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert!(
            matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
            "{name}: paid"
        );
    }
}
