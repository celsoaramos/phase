//! Cartas que a varredura dos decks do MagicFinder (10/12/2026) marcava como
//! "o motor não joga por inteiro".
//!
//! - **Corrompido** (Skrelv's Hive e o ciclo de Phyrexia: All Will Be One):
//!   "As long as an opponent has three or more poison counters, …" é lido na
//!   passada de camadas, e o veneno não marcava as camadas como sujas — o efeito
//!   só ligava quando outra coisa mexia nelas.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;

const CORRUPTED_LIFELINK: &str =
    "As long as an opponent has three or more poison counters, creatures you control have lifelink.";

const POISON_EACH_OPPONENT: &str = "{0}: Each opponent gets three poison counters.";

#[test]
fn corrupted_static_turns_on_as_soon_as_the_opponent_reaches_three_poison() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Skrelv's Hive Stand-in", 0, 1, CORRUPTED_LIFELINK);
    let bear = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let poisoner = scenario
        .add_creature_from_oracle(P0, "Poisoner", 1, 1, POISON_EACH_OPPONENT)
        .id();

    let mut runner = scenario.build();
    assert!(
        !runner.state().objects[&bear].has_keyword(&Keyword::Lifelink),
        "reach guard: no lifelink before the opponent has poison"
    );

    runner.activate(poisoner, 0).resolve();
    assert_eq!(runner.state().players[P1.0 as usize].poison_counters, 3);
    assert!(
        runner.state().objects[&bear].has_keyword(&Keyword::Lifelink),
        "CR 613.1: the corrupted static must apply once the opponent has three poison"
    );
}

const DROWN_IN_THE_LOCH: &str = "Choose one —\n• Counter target spell with mana value less than or equal to the number of cards in its controller's graveyard.\n• Destroy target creature with mana value less than or equal to the number of cards in its controller's graveyard.";

/// CR 404.1 + CR 202.3: Drown in the Loch's destroy mode reaches only a
/// creature whose mana value fits its controller's graveyard count.
#[test]
fn drown_in_the_loch_reads_the_targets_controllers_graveyard() {
    use engine::game::filter::{matches_target_filter, FilterContext};
    use engine::types::ability::Effect;
    use engine::types::mana::ManaCost;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let drown = scenario
        .add_spell_to_hand_from_oracle(P0, "Drown in the Loch", true, DROWN_IN_THE_LOCH)
        .id();
    let two_drop = scenario
        .add_creature(P1, "Two Drop", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let three_drop = scenario
        .add_creature(P1, "Three Drop", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    scenario.add_spell_to_graveyard(P1, "Gone One", true);
    scenario.add_spell_to_graveyard(P1, "Gone Two", true);

    let runner = scenario.build();
    let state = runner.state();
    let target = state.objects[&drown]
        .abilities
        .iter()
        .find_map(|a| match &*a.effect {
            Effect::Destroy { target, .. } => Some(target.clone()),
            _ => None,
        })
        .expect("destroy mode");
    let ctx = FilterContext::from_source(state, drown);
    assert!(matches_target_filter(state, two_drop, &target, &ctx));
    assert!(
        !matches_target_filter(state, three_drop, &target, &ctx),
        "mana value 3 exceeds the two cards in its controller's graveyard"
    );
}

const HOWLPACK_PIPER: &str = "This spell can't be countered.\n{1}{G}, {T}: You may put a creature card from your hand onto the battlefield. If it's a Wolf or Werewolf, untap this creature. Activate only as a sorcery.\nDaybound";

fn run_howlpack_piper(subtype: &str) -> (bool, bool) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let piper = scenario
        .add_creature_from_oracle(P0, "Howlpack Piper", 2, 2, HOWLPACK_PIPER)
        .id();
    let put = scenario
        .add_creature_to_hand(P0, "Hand Creature", 2, 2)
        .with_subtypes(vec![subtype])
        .id();
    scenario.with_mana_pool(
        P0,
        vec![
            ManaUnit::new(ManaType::Green, engine::types::ObjectId(0), false, vec![]),
            ManaUnit::new(ManaType::Green, engine::types::ObjectId(0), false, vec![]),
        ],
    );
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: piper,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate Howlpack Piper");
    for _ in 0..20 {
        let waiting = runner.state().waiting_for.clone();
        match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => {
                let legal = engine::ai_support::legal_actions(runner.state());
                let pick = legal
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{}", put.0)))
                    .cloned()
                    .unwrap_or_else(|| panic!("no pick for {other:?}: {legal:?}"));
                runner.act(pick).expect("pick the hand creature");
            }
        }
    }
    (
        runner.state().objects[&put].zone == Zone::Battlefield,
        runner.state().objects[&piper].tapped,
    )
}

/// CR 608.2c: Howlpack Piper untaps only when the card it put is a Wolf or Werewolf.
#[test]
fn howlpack_piper_untaps_only_for_a_wolf_or_werewolf() {
    assert_eq!(
        run_howlpack_piper("Wolf"),
        (true, false),
        "Wolf: Piper untaps"
    );
    assert_eq!(
        run_howlpack_piper("Werewolf"),
        (true, false),
        "Werewolf: Piper untaps"
    );
    assert_eq!(
        run_howlpack_piper("Bear"),
        (true, true),
        "Bear: Piper stays tapped"
    );
}

const CURATORS_WARD: &str = "Enchant permanent\nEnchanted permanent has hexproof.\nWhen enchanted permanent leaves the battlefield, if it was historic, draw two cards.";

/// Hand size after the enchanted permanent dies.
fn curators_ward_hand_after_death(legendary_host: bool) -> usize {
    use engine::game::effects::attach;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut host = scenario.add_creature(P0, "Ward Host", 2, 2);
    if legendary_host {
        host.as_legendary();
    }
    let host = host.id();
    let aura = scenario
        .add_enchantment_from_oracle(P0, "Curator's Ward", CURATORS_WARD)
        .with_subtypes(vec!["Aura"])
        .id();
    for i in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    let mut runner = scenario.build();
    attach::attach_to(runner.state_mut(), aura, host);
    runner
        .state_mut()
        .objects
        .get_mut(&host)
        .expect("host")
        .damage_marked = 99;
    runner.pass_both_players();
    runner.advance_until_stack_empty();
    assert_ne!(
        runner.state().objects.get(&host).map(|o| o.zone),
        Some(Zone::Battlefield)
    );
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.owner == P0 && o.zone == Zone::Hand)
        .count()
}

/// CR 700.6 + CR 603.10: Curator's Ward draws two only when the permanent that
/// left was historic.
#[test]
fn curators_ward_draws_only_for_a_historic_permanent() {
    assert_eq!(
        curators_ward_hand_after_death(true),
        2,
        "legendary host: draw two"
    );
    assert_eq!(
        curators_ward_hand_after_death(false),
        0,
        "nonhistoric host: no draw"
    );
}

const SORIN_LORD_OF_INNISTRAD: &str = "[+1]: Create a 1/1 black Vampire creature token with lifelink.\n[−2]: You get an emblem with \"Creatures you control get +1/+0.\"\n[−6]: Destroy up to three target creatures and/or other planeswalkers. Return each card put into a graveyard this way to the battlefield under your control.";

/// CR 608.2c + CR 400.7: Sorin's −6 returns the destroyed cards under your
/// control.
#[test]
fn sorin_ultimate_returns_the_destroyed_cards_under_your_control() {
    use engine::game::ability_utils::build_resolved_from_def_with_targets;
    use engine::game::effects::resolve_ability_chain;
    use engine::types::ability::TargetRef;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let sorin = scenario
        .add_creature_from_oracle(
            P0,
            "Sorin, Lord of Innistrad",
            0,
            3,
            SORIN_LORD_OF_INNISTRAD,
        )
        .id();
    let first = scenario.add_creature(P1, "First Victim", 3, 3).id();
    let second = scenario.add_creature(P1, "Second Victim", 2, 2).id();
    let mut runner = scenario.build();

    let def = runner.state().objects[&sorin]
        .abilities
        .iter()
        .find(|a| format!("{:?}", a.cost).contains("-6"))
        .cloned()
        .expect("−6 ability");
    let ability = build_resolved_from_def_with_targets(
        &def,
        sorin,
        P0,
        vec![TargetRef::Object(first), TargetRef::Object(second)],
    );
    let mut events = Vec::new();
    resolve_ability_chain(runner.state_mut(), &ability, &mut events, 0).expect("resolve −6");

    let back: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name.ends_with("Victim"))
        .map(|o| (o.name.clone(), o.controller))
        .collect();
    assert_eq!(back.len(), 2, "both destroyed creatures return: {back:?}");
    assert!(
        back.iter().all(|(_, c)| *c == P0),
        "under your control: {back:?}"
    );
}

const BREACH_THE_MULTIVERSE: &str = "Each player mills ten cards. For each player, choose a creature or planeswalker card in that player's graveyard. Put those cards onto the battlefield under your control. Then each creature you control becomes a Phyrexian in addition to its other types.";

/// CR 608.2c: Breach the Multiverse takes ONE creature from EACH player's
/// graveyard, both under the caster's control.
#[test]
fn breach_the_multiverse_takes_one_creature_from_each_graveyard() {
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_to_graveyard(P0, "Mine A", 2, 2);
    scenario.add_creature_to_graveyard(P0, "Mine B", 3, 3);
    scenario.add_creature_to_graveyard(P1, "Theirs A", 4, 4);
    scenario.add_creature_to_graveyard(P1, "Theirs B", 5, 5);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Breach the Multiverse", false, BREACH_THE_MULTIVERSE)
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).resolve();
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

    let back: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield)
        .map(|o| (o.name.clone(), o.owner, o.controller))
        .collect();
    let mine = back.iter().filter(|(_, o, _)| *o == P0).count();
    let theirs = back.iter().filter(|(_, o, _)| *o == P1).count();
    assert_eq!((mine, theirs), (1, 1), "one from each graveyard: {back:?}");
    assert!(
        back.iter().all(|(_, _, c)| *c == P0),
        "under your control: {back:?}"
    );
}

const JHOIRA_WEATHERLIGHT_CORSAIR: &str = "Whenever Jhoira enters or attacks, target opponent reveals cards from the top of their library until they reveal a historic permanent card. You put that card onto the battlefield under your control and lose life equal to that permanent's mana value. That player puts the rest of the revealed cards on the bottom of their library in a random order. (Artifacts, legendaries, and Sagas are historic.)";

/// CR 119.3: Jhoira's controller takes the historic permanent and loses life
/// equal to its mana value; the opponent who revealed it loses nothing.
#[test]
fn jhoira_controller_loses_life_equal_to_the_taken_permanent() {
    use engine::game::ability_utils::build_resolved_from_def_with_targets;
    use engine::game::effects::resolve_ability_chain;
    use engine::types::ability::TargetRef;
    use engine::types::card_type::CoreType;
    use engine::types::mana::ManaCost;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let jhoira = scenario
        .add_creature_from_oracle(
            P0,
            "Jhoira, Weatherlight Corsair",
            3,
            3,
            JHOIRA_WEATHERLIGHT_CORSAIR,
        )
        .id();
    scenario.with_library_top(P1, &["Plain Card"]);
    let relic = scenario.add_card_to_library_top(P1, "Three Relic");
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&relic).unwrap();
        obj.card_types.core_types.push(CoreType::Artifact);
        obj.base_card_types = obj.card_types.clone();
        obj.mana_cost = ManaCost::Cost {
            shards: vec![],
            generic: 3,
        };
    }
    let life = |r: &engine::game::scenario::GameRunner, p: usize| r.state().players[p].life;
    let (mine, theirs) = (life(&runner, 0), life(&runner, 1));

    let trigger = runner.state().objects[&jhoira].trigger_definitions[0]
        .definition
        .execute
        .as_deref()
        .cloned()
        .expect("trigger body");
    let ability =
        build_resolved_from_def_with_targets(&trigger, jhoira, P0, vec![TargetRef::Player(P1)]);
    let mut events = Vec::new();
    resolve_ability_chain(runner.state_mut(), &ability, &mut events, 0).expect("resolve trigger");

    let relic_obj = &runner.state().objects[&relic];
    assert_eq!(
        (relic_obj.zone, relic_obj.controller),
        (Zone::Battlefield, P0)
    );
    assert_eq!(life(&runner, 0), mine - 3, "Jhoira's controller loses 3");
    assert_eq!(life(&runner, 1), theirs, "the opponent loses nothing");
}

const ELSPETH_CHAPTER_TWO: &str =
    "Noncreature spells your opponents cast cost {2} more to cast until your next turn.";

/// CR 601.2f: Elspeth Conquers Death chapter II raises the cost of the
/// opponents' noncreature spells by {2}; their creature spells and the
/// controller's own spells are untouched.
#[test]
fn elspeth_conquers_death_chapter_two_taxes_opponent_noncreature_spells() {
    use engine::game::ability_utils::build_resolved_from_def_with_targets;
    use engine::game::casting::display_spell_cost;
    use engine::game::effects::resolve_ability_chain;
    use engine::types::mana::ManaCost;

    let one = || ManaCost::Cost {
        shards: vec![],
        generic: 1,
    };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    // The chapter II line, read as the body of a spell (the Saga shell is
    // the chapter trigger; the clause under test is the same).
    let saga = scenario
        .add_spell_to_hand_from_oracle(P0, "Elspeth Conquers Death", false, ELSPETH_CHAPTER_TWO)
        .id();
    let their_instant = scenario
        .add_spell_to_hand_from_oracle(P1, "Their Instant", true, "Draw a card.")
        .with_mana_cost(one())
        .id();
    let their_creature = scenario
        .add_creature_to_hand_from_oracle(P1, "Their Bear", 2, 2, "")
        .with_mana_cost(one())
        .id();
    let my_instant = scenario
        .add_spell_to_hand_from_oracle(P0, "My Instant", true, "Draw a card.")
        .with_mana_cost(one())
        .id();
    let mut runner = scenario.build();

    let chapter = runner.state().objects[&saga]
        .abilities
        .first()
        .cloned()
        .expect("chapter II");
    let ability = build_resolved_from_def_with_targets(&chapter, saga, P0, vec![]);
    let mut events = Vec::new();
    resolve_ability_chain(runner.state_mut(), &ability, &mut events, 0)
        .expect("resolve chapter II");

    let generic = |r: &engine::game::scenario::GameRunner, p, id| match display_spell_cost(
        r.state(),
        p,
        id,
    ) {
        Some(ManaCost::Cost { generic, .. }) => generic,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        generic(&runner, P1, their_instant),
        3,
        "opponent's instant costs {{2}} more"
    );
    assert_eq!(
        generic(&runner, P1, their_creature),
        1,
        "creature spells are untouched"
    );
    assert_eq!(
        generic(&runner, P0, my_instant),
        1,
        "your own spells are untouched"
    );
}
